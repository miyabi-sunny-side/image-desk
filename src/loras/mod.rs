//! The LoRAs the user installs from Civitai: fetched into the `models` folder of ComfyUI (into
//! `loras/image-desk`), kept in the database of the desk, and drawn with as a prompt names them
//! (`<lora:name:strength>`). The fetches go on in the background, one after another, and take
//! up again where they were cut off when the desk starts.
pub mod civitai;
pub mod routes;
pub mod store;

use image_desk_catalog::Family;
use rusqlite::Connection;
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};
use tokio::sync::Notify;

use crate::fetch;
use crate::jobs::now;
use crate::orders::Used;
use crate::prompt::{self, Is, Item, Problem};
use crate::tags::lookup::{Candidate, Refused};
use crate::tags::text::fold;
use civitai::Image;
use store::{Changes, Lora, State};

type Result<T> = std::result::Result<T, Refused>;

/// How many LoRAs a completion holds at most.
const SUGGESTED: usize = 5;

/// The LoRAs of the desk, and the fetches that install them. Clones share them.
#[derive(Clone)]
pub struct Loras {
    shared: Arc<Shared>,
}

struct Shared {
    /// The database of the desk.
    db: Mutex<Connection>,
    /// The models folder of ComfyUI, when the settings name one.
    models: Option<PathBuf>,
    /// Whether the restricted categories are shown.
    on: bool,
    http: reqwest::Client,
    /// HTTP client for preview images that re-validates every redirect hop against allowed image
    /// origins.
    preview_http: reqwest::Client,
    /// The LoRA being fetched, and how many of its bytes are there.
    fetching: Mutex<Option<(i64, u64)>>,
    /// The fetch running is to stop.
    stop: AtomicBool,
    /// There is a fetch to begin.
    wake: Notify,
    /// Where Civitai is asked.
    sites: civitai::Sites,
}

/// The most bytes of an answer of the API of Civitai the desk reads.
const MOST_ANSWER: usize = 8 << 20;
/// The most bytes of a preview.
const MOST_PREVIEW: usize = 16 << 20;

/// Maximum redirect hops followed when fetching a preview image.
const MAX_PREVIEW_REDIRECTS: usize = 5;

/// Redirect policy for preview image fetches: allows only redirects whose target origin is in
/// `sites.image()`, up to [`MAX_PREVIEW_REDIRECTS`] hops.
fn preview_redirect_policy(sites: civitai::Sites) -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= MAX_PREVIEW_REDIRECTS {
            attempt.error("too many redirects")
        } else if !sites.image(attempt.url().as_str()) {
            attempt.error("redirect to disallowed image host")
        } else {
            attempt.follow()
        }
    })
}

/// The type of the picture `bytes` are, by how they begin: PNG, JPEG, WebP or GIF.
fn picture_kind(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.get(..4) == Some(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else if bytes.starts_with(b"GIF8") {
        Some("image/gif")
    } else {
        None
    }
}

/// The body of `answer`, `what` it is, when it is `most` bytes at most: read no further.
async fn read_most(mut answer: reqwest::Response, most: usize, what: &str) -> Result<Vec<u8>> {
    let larger = || {
        Refused::Failed(format!(
            "{what}: the answer is larger than {} MiB",
            most >> 20
        ))
    };
    if answer
        .content_length()
        .is_some_and(|length| length > u64::try_from(most).unwrap_or(u64::MAX))
    {
        return Err(larger());
    }
    let mut body = Vec::new();
    while let Some(chunk) = answer.chunk().await.map_err(|error| {
        Refused::Failed(format!("{what}: {}", crate::whole(&error.without_url())))
    })? {
        if body.len() + chunk.len() > most {
            return Err(larger());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

impl std::fmt::Debug for Loras {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Loras")
            .field("models", &self.shared.models)
            .finish_non_exhaustive()
    }
}

/// How far the fetch of a LoRA is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
}

/// A LoRA as the page is told of it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct View {
    pub id: i64,
    pub name: String,
    pub title: String,
    pub version: String,
    pub site: String,
    pub model_id: u64,
    pub version_id: u64,
    /// Where the publisher shows it.
    pub page: String,
    pub base_model: String,
    pub family: Option<Family>,
    pub trained_words: Vec<String>,
    pub strength: f64,
    pub size: u64,
    pub state: State,
    pub error: Option<String>,
    pub progress: Option<Progress>,
    /// Its preview: for all ages while the restricted categories are off.
    pub preview: Option<Image>,
    pub created: i64,
    pub updated: i64,
    /// What a prompt is written with when it is chosen, as a completion writes it.
    pub insert: String,
}

/// A LoRA a completion found.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FoundLora {
    pub kind: Candidate,
    pub id: i64,
    pub name: String,
    pub title: String,
    pub strength: f64,
    /// What is put into the prompt when it is chosen: the LoRA and its trained words.
    pub insert: String,
}

/// What the user asks to install.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asked {
    /// The address or the number of a model of Civitai.
    pub source: String,
    pub version: Option<u64>,
    /// The name a prompt writes it by: made of its title when none is given.
    pub name: Option<String>,
}

/// Query parameters for searching LoRAs on Civitai / Civitai.red.
#[derive(Debug, Clone, Default)]
pub struct SearchQuery {
    pub site: Option<String>,
    pub q: Option<String>,
    pub base_model: Option<String>,
    pub sort: Option<String>,
    pub cursor: Option<String>,
    pub limit: Option<u32>,
}

/// Answer of `GET /api/loras/search`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SearchAnswer {
    pub items: Vec<civitai::SearchModel>,
    pub next_cursor: Option<String>,
    pub has_key: bool,
}

/// Errors from Civitai search and search preview proxy.
#[derive(Debug)]
pub enum SearchError {
    Bad(String),
    Unauthorized(axum::http::StatusCode, String),
    RateLimited(String),
    Upstream(String),
    Internal(String),
}

impl Loras {
    /// The LoRAs of `conn`, the database of the desk, installed into the models folder of
    /// ComfyUI `models` when there is one; the restricted categories are shown when `on`. The
    /// fetches a stop of the desk cut off wait to be taken up again.
    ///
    /// # Errors
    ///
    /// When the database fails, or the HTTP client cannot be made.
    pub fn new(
        conn: Connection,
        models: Option<PathBuf>,
        on: bool,
    ) -> std::result::Result<Self, String> {
        store::resume_cut(&conn, now()).map_err(|error| format!("the LoRAs: {error:?}"))?;
        let sites = civitai::Sites::here();
        let preview_http = fetch::client_with_redirect(preview_redirect_policy(sites.clone()))?;
        Ok(Self {
            shared: Arc::new(Shared {
                db: Mutex::new(conn),
                models,
                on,
                http: fetch::client()?,
                preview_http,
                fetching: Mutex::new(None),
                stop: AtomicBool::new(false),
                wake: Notify::new(),
                sites,
            }),
        })
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.shared
            .db
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn fetching(&self) -> Option<(i64, u64)> {
        *self
            .shared
            .fetching
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn set_fetching(&self, fetching: Option<(i64, u64)>) {
        *self
            .shared
            .fetching
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = fetching;
    }

    /// Whether LoRAs can be installed: the settings name the models folder of ComfyUI.
    #[must_use]
    pub fn installs(&self) -> bool {
        self.shared.models.is_some()
    }

    fn view(&self, lora: Lora) -> View {
        let progress = self
            .fetching()
            .filter(|(id, _)| *id == lora.id && lora.state == State::Fetching)
            .map(|(_, done)| Progress {
                done,
                total: lora.size,
            });
        View {
            insert: insert(&lora),
            page: format!(
                "{}/models/{}?modelVersionId={}",
                lora.site, lora.model_id, lora.version_id
            ),
            // fetched by the desk and given from its own address: the page asks no other site
            preview: civitai::preview(&lora.images, self.shared.on).map(|image| Image {
                url: format!("/api/loras/{}/preview", lora.id),
                level: image.level,
            }),
            id: lora.id,
            name: lora.name,
            title: lora.title,
            version: lora.version,
            site: lora.site,
            model_id: lora.model_id,
            version_id: lora.version_id,
            base_model: lora.base_model,
            family: lora.family,
            trained_words: lora.trained_words,
            strength: lora.strength,
            size: lora.size,
            state: lora.state,
            error: lora.error,
            progress,
            created: lora.created,
            updated: lora.updated,
        }
    }

    fn found(&self, id: i64) -> Result<Lora> {
        store::get(&self.db(), id)?
            .ok_or_else(|| Refused::NotFound(format!("there is no LoRA {id}")))
    }

    /// The LoRAs, the last added first; those of `family` alone when one is given.
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn list(&self, family: Option<Family>) -> Result<Vec<View>> {
        let loras = store::list(&self.db())?;
        Ok(loras
            .into_iter()
            .filter(|lora| family.is_none() || lora.family == family)
            .map(|lora| self.view(lora))
            .collect())
    }

    /// LoRA `id`.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] when there is no such LoRA.
    pub fn get(&self, id: i64) -> Result<View> {
        Ok(self.view(self.found(id)?))
    }

    /// Asks Civitai for the LoRA `asked` names, and has it fetched after those asked for before.
    ///
    /// # Errors
    ///
    /// [`Refused::Conflict`] when no models folder is set or the LoRA is installed already,
    /// [`Refused::Bad`] when the source names no LoRA, and [`Refused::NotFound`] or
    /// [`Refused::Failed`] when Civitai does not tell of it.
    pub async fn add(&self, asked: &Asked) -> Result<View> {
        if !self.installs() {
            return Err(Refused::Conflict(
                "no LoRA can be installed: the settings name no models folder of ComfyUI \
                 (comfyui_models)"
                    .to_owned(),
            ));
        }
        let wanted = civitai::asked(&asked.source, asked.version, &self.shared.sites)
            .map_err(Refused::Bad)?;
        let name = asked
            .name
            .as_deref()
            .map(civitai::checked_name)
            .transpose()
            .map_err(Refused::Bad)?;
        let key = store::key(&self.db())?.filter(|_| civitai::takes_key(&wanted.site));
        let version = if let Some(version) = wanted.version {
            version
        } else {
            let model = wanted.model.unwrap_or_default();
            let text = self
                .ask(
                    &format!("{}/api/v1/models/{model}", wanted.site),
                    key.as_deref(),
                )
                .await?;
            civitai::latest(&text).map_err(Refused::Bad)?
        };
        let text = self
            .ask(
                &format!("{}/api/v1/model-versions/{version}", wanted.site),
                key.as_deref(),
            )
            .await?;
        let version = civitai::version(&text, &self.shared.sites).map_err(Refused::Bad)?;
        let lora = {
            let db = self.db();
            let name = match name {
                Some(name) => name,
                None => civitai::name_for(&version.title, |name| {
                    store::taken(&db, name).unwrap_or(true)
                }),
            };
            let family = civitai::family_of(&version.base_model);
            store::add(&db, &version, &wanted.site, &name, family, now())?
        };
        self.shared.wake.notify_one();
        Ok(self.view(lora))
    }

    /// The preview of LoRA `id`, fetched from Civitai: its type and its bytes.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] when there is no such LoRA or it has no preview, and
    /// [`Refused::Failed`] when Civitai does not give it.
    pub async fn preview(&self, id: i64) -> Result<(String, Vec<u8>)> {
        let lora = self.found(id)?;
        let image = civitai::preview(&lora.images, self.shared.on)
            .filter(|image| self.shared.sites.image(&image.url))
            .ok_or_else(|| Refused::NotFound(format!("LoRA {id} has no preview")))?;
        let failed = |error: reqwest::Error| {
            Refused::Failed(format!(
                "the preview: {}",
                crate::whole(&error.without_url())
            ))
        };
        let answer = self
            .shared
            .preview_http
            .get(&image.url)
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(failed)?;
        if !answer.status().is_success() {
            return Err(Refused::Failed(format!(
                "the preview: HTTP {}",
                answer.status()
            )));
        }
        let bytes = read_most(answer, MOST_PREVIEW, "the preview").await?;
        // told by what it is, not by what Civitai says it is
        let kind = picture_kind(&bytes)
            .ok_or_else(|| Refused::Failed("the preview is no picture".to_owned()))?;
        Ok((kind.to_owned(), bytes))
    }

    fn search_url(
        &self,
        query: &SearchQuery,
    ) -> std::result::Result<(String, reqwest::Url), SearchError> {
        let origin = self
            .shared
            .sites
            .search_origin(query.site.as_deref())
            .map_err(|_| {
                SearchError::Bad(
                    "指定されたサイトは検索できません（civitai.com または civitai.red を指定してください）。"
                        .to_owned(),
                )
            })?;
        let limit = query.limit.unwrap_or(20);
        if !(1..=50).contains(&limit) {
            return Err(SearchError::Bad(
                "取得件数（limit）は 1〜50 の範囲で指定してください。".to_owned(),
            ));
        }
        let sort = query
            .sort
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("Most Downloaded");
        if !matches!(sort, "Most Downloaded" | "Highest Rated" | "Newest") {
            return Err(SearchError::Bad(
                "指定された並び順は利用できません。".to_owned(),
            ));
        }
        let mut url = reqwest::Url::parse(&format!("{origin}/api/v1/models"))
            .map_err(|_| SearchError::Bad("検索先 URL を組み立てられませんでした。".to_owned()))?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs.append_pair("types", "LORA");
            pairs.append_pair("limit", &limit.to_string());
            pairs.append_pair("sort", sort);
            if !self.shared.on {
                pairs.append_pair("nsfw", "false");
            }
            if let Some(q) = query.q.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                pairs.append_pair("query", q);
            }
            if let Some(base) = query
                .base_model
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                pairs.append_pair("baseModels", base);
            }
            if let Some(cursor) = query
                .cursor
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                pairs.append_pair("cursor", cursor);
            }
        }
        Ok((origin, url))
    }

    /// Searches LoRAs on Civitai or Civitai.red via `/api/v1/models`.
    ///
    /// # Errors
    ///
    /// Returns [`SearchError`] on invalid parameters, upstream authentication/rate-limit/network
    /// failures, or database errors.
    pub async fn search(
        &self,
        query: &SearchQuery,
    ) -> std::result::Result<SearchAnswer, SearchError> {
        let (origin, url) = self.search_url(query)?;
        let stored_key =
            store::key(&self.db()).map_err(|error| SearchError::Internal(format!("{error:?}")))?;
        let has_key = stored_key.is_some();
        let mut request = self
            .shared
            .http
            .get(url.as_str())
            .timeout(Duration::from_secs(30));
        if let Some(key) = stored_key
            .as_deref()
            .filter(|_| civitai::takes_key(url.as_str()))
        {
            request = request.bearer_auth(key);
        }
        let answer = request.send().await.map_err(|error| {
            tracing::warn!(
                error = %crate::whole(&error.without_url()),
                "Civitai search request failed"
            );
            SearchError::Upstream("Civitai との通信に失敗しました。".to_owned())
        })?;
        let status = answer.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            let code = axum::http::StatusCode::from_u16(status.as_u16())
                .unwrap_or(axum::http::StatusCode::UNAUTHORIZED);
            return Err(SearchError::Unauthorized(
                code,
                "API キーが必要または無効です。設定画面で Civitai API キーを確認してください。"
                    .to_owned(),
            ));
        }
        if status == reqwest::StatusCode::TOO_MANY_REQUESTS {
            return Err(SearchError::RateLimited(
                "Civitai のアクセス制限に達しました。少し待ってから再試行してください。".to_owned(),
            ));
        }
        if !status.is_success() {
            return Err(SearchError::Upstream(format!(
                "Civitai からエラーが返りました（HTTP {}）。",
                status.as_u16()
            )));
        }
        let bytes = read_most(answer, MOST_ANSWER, "the search")
            .await
            .map_err(|error| {
                tracing::warn!(?error, "failed to read Civitai search response");
                SearchError::Upstream("Civitai の応答を読み込めませんでした。".to_owned())
            })?;
        let text = String::from_utf8(bytes)
            .map_err(|_| SearchError::Upstream("Civitai の応答が不正な形式でした。".to_owned()))?;
        let mut page = civitai::parse_search(&text, &origin, &self.shared.sites, self.shared.on)
            .map_err(|error| {
                tracing::warn!(%error, "failed to parse Civitai search response");
                SearchError::Upstream("Civitai の応答を解析できませんでした。".to_owned())
            })?;
        let installed: std::collections::HashMap<u64, State> = store::list(&self.db())
            .map_err(|error| SearchError::Internal(format!("{error:?}")))?
            .into_iter()
            .map(|lora| (lora.version_id, lora.state))
            .collect();
        for model in &mut page.items {
            for ver in &mut model.versions {
                ver.installed_state = installed.get(&ver.version_id).copied();
                if let Some(raw_url) = ver.preview.take()
                    && let Ok(proxy) = reqwest::Url::parse_with_params(
                        "http://desk/api/loras/search/preview",
                        &[("url", raw_url)],
                    )
                {
                    ver.preview = Some(format!(
                        "{}?{}",
                        proxy.path(),
                        proxy.query().unwrap_or_default()
                    ));
                }
            }
        }
        Ok(SearchAnswer {
            items: page.items,
            next_cursor: page.next_cursor,
            has_key,
        })
    }

    /// Proxies a Civitai search preview image after strict SSRF and magic-byte checks.
    ///
    /// # Errors
    ///
    /// Returns [`SearchError::Bad`] for disallowed hosts or [`SearchError::Upstream`] on fetch or
    /// image validation failure.
    pub async fn search_preview(
        &self,
        url: &str,
    ) -> std::result::Result<(String, Vec<u8>), SearchError> {
        if !self.shared.sites.image(url) {
            return Err(SearchError::Bad(
                "許可されていない画像 URL です。".to_owned(),
            ));
        }
        let answer = self
            .shared
            .preview_http
            .get(url)
            .timeout(Duration::from_secs(30))
            .send()
            .await
            .map_err(|error| {
                tracing::warn!(
                    error = %crate::whole(&error.without_url()),
                    "Civitai preview fetch failed"
                );
                SearchError::Upstream("プレビュー画像の取得に失敗しました。".to_owned())
            })?;
        if !answer.status().is_success() {
            return Err(SearchError::Upstream(format!(
                "プレビュー画像の取得に失敗しました（HTTP {}）。",
                answer.status().as_u16()
            )));
        }
        let bytes = read_most(answer, MOST_PREVIEW, "the preview")
            .await
            .map_err(|error| {
                tracing::warn!(?error, "failed to read Civitai preview response");
                SearchError::Upstream("プレビュー画像を読み込めませんでした。".to_owned())
            })?;
        let kind = picture_kind(&bytes).ok_or_else(|| {
            SearchError::Upstream("プレビュー画像が対応していない形式でした。".to_owned())
        })?;
        Ok((kind.to_owned(), bytes))
    }

    /// What Civitai answers at `url`.
    async fn ask(&self, url: &str, key: Option<&str>) -> Result<String> {
        let mut request = self.shared.http.get(url);
        if let Some(key) = key {
            request = request.bearer_auth(key);
        }
        let failed = |error: reqwest::Error| {
            Refused::Failed(format!("{url}: {}", crate::whole(&error.without_url())))
        };
        let answer = request.send().await.map_err(failed)?;
        let status = answer.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            return Err(Refused::NotFound(format!(
                "{url}: Civitai has no such model"
            )));
        }
        if !status.is_success() {
            return Err(Refused::Failed(format!("{url}: HTTP {status}")));
        }
        let bytes = read_most(answer, MOST_ANSWER, url).await?;
        String::from_utf8(bytes)
            .map_err(|_| Refused::Failed(format!("{url}: the answer is no text")))
    }

    /// Keeps `changes` of LoRA `id`.
    ///
    /// # Errors
    ///
    /// As [`store::change`].
    pub fn change(&self, id: i64, changes: &Changes) -> Result<View> {
        let lora = store::change(&self.db(), id, changes, now())?;
        Ok(self.view(lora))
    }

    /// Stops the fetch of LoRA `id`, which keeps what came.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] when there is no such LoRA, [`Refused::Conflict`] when it is not
    /// being fetched or waiting to be.
    pub fn cancel(&self, id: i64) -> Result<View> {
        let lora = self.found(id)?;
        let waiting = [State::Waiting];
        if lora.state == State::Waiting
            && store::shift(&self.db(), id, &waiting, State::Stopped, now())?
        {
            return self.get(id);
        }
        // being fetched, or begun since it was read: a fetch clears the stop before it begins
        if self.found(id)?.state != State::Fetching {
            return Err(Refused::Conflict(format!("LoRA {id} is not being fetched")));
        }
        self.shared.stop.store(true, Ordering::Relaxed);
        self.get(id)
    }

    /// Has LoRA `id`, stopped or failed, be fetched again from where it was.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] when there is no such LoRA, [`Refused::Conflict`] when it is
    /// fetched or being fetched.
    pub fn resume(&self, id: i64) -> Result<View> {
        self.found(id)?;
        let stopped = [State::Stopped, State::Failed];
        if !store::shift(&self.db(), id, &stopped, State::Waiting, now())? {
            return Err(Refused::Conflict(format!("LoRA {id} is not stopped")));
        }
        self.shared.wake.notify_one();
        self.get(id)
    }

    /// Removes LoRA `id` with its file, stopping its fetch first.
    ///
    /// # Errors
    ///
    /// [`Refused::NotFound`] when there is no such LoRA, [`Refused::Failed`] when its file
    /// cannot be removed.
    pub async fn delete(&self, id: i64) -> Result<()> {
        let lora = self.found(id)?;
        if self.fetching().is_some_and(|(fetched, _)| fetched == id) {
            self.shared.stop.store(true, Ordering::Relaxed);
            for _ in 0..100 {
                if self.fetching().is_none_or(|(fetched, _)| fetched != id) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
        store::delete(&self.db(), id)?;
        if let Some(models) = &self.shared.models {
            let file = models.join(&lora.file);
            for path in [fetch::part(&file), file] {
                match std::fs::remove_file(&path) {
                    Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                        return Err(Refused::Failed(format!("{}: {error}", path.display())));
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// Whether the user gave the key of Civitai.
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn has_key(&self) -> Result<bool> {
        Ok(store::key(&self.db())?.is_some())
    }

    /// Keeps `key` as the key of Civitai, or lets it go.
    ///
    /// # Errors
    ///
    /// As [`store::set_key`].
    pub fn set_key(&self, key: Option<&str>) -> Result<()> {
        store::set_key(&self.db(), key)
    }

    /// Sees to the LoRAs `items` name, for a model of `family`: each takes the strength it is
    /// drawn at, or tells why it cannot be drawn with. Answers with those that can.
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn check(&self, items: &mut [Item], family: Family) -> Result<Vec<Used>> {
        let db = self.db();
        let mut used = Vec::new();
        for item in items.iter_mut().filter(|item| item.kind == Is::Lora) {
            let name = item.name.clone().unwrap_or_default();
            let Some(lora) = store::named(&db, &name)? else {
                item.problem = Some(Problem::Missing);
                continue;
            };
            let strength = item.strength.unwrap_or(lora.strength);
            item.strength = Some(strength);
            item.problem = problem(&lora, family)
                .or_else(|| (strength.abs() > store::STRENGTH_MOST).then_some(Problem::Strength));
            if item.problem.is_none() {
                used.push(Used {
                    name: lora.name,
                    file: lora.file,
                    strength,
                });
            }
        }
        Ok(used)
    }

    /// The LoRAs of `family`, fetched, whose name or a word of whose title begins with what
    /// was `typed`.
    ///
    /// # Errors
    ///
    /// When the database fails.
    pub fn suggest(&self, typed: &str, family: Family) -> Result<Vec<FoundLora>> {
        let typed = fold(typed);
        if typed.is_empty() {
            return Ok(Vec::new());
        }
        let begins = |text: &str| {
            let folded = fold(text);
            folded.starts_with(&typed)
                || folded
                    .match_indices('_')
                    .any(|(at, _)| folded[at + 1..].starts_with(&typed))
        };
        let mut found: Vec<FoundLora> = store::list(&self.db())?
            .into_iter()
            .filter(|lora| problem(lora, family).is_none())
            .filter(|lora| begins(&lora.name) || begins(&lora.title))
            .map(|lora| FoundLora {
                kind: Candidate::Lora,
                insert: insert(&lora),
                id: lora.id,
                name: lora.name,
                title: lora.title,
                strength: lora.strength,
            })
            .collect();
        found.sort_by(|one, other| one.name.cmp(&other.name));
        found.truncate(SUGGESTED);
        Ok(found)
    }

    /// Fetches the LoRAs asked for, one after another, for as long as the desk runs.
    pub async fn work(self) {
        loop {
            let next = if self.installs() {
                store::next(&self.db())
            } else {
                Ok(None)
            };
            match next {
                Ok(Some(lora)) => self.fetch(lora).await,
                Ok(None) => {
                    let _ =
                        tokio::time::timeout(Duration::from_secs(30), self.shared.wake.notified())
                            .await;
                }
                Err(error) => {
                    tracing::error!(?error, "the LoRAs to fetch cannot be read");
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
            }
        }
    }

    /// Fetches `lora` into the models folder, and notes how it ended.
    async fn fetch(&self, lora: Lora) {
        let Some(models) = self.shared.models.clone() else {
            return;
        };
        self.shared.stop.store(false, Ordering::Relaxed);
        // stopped or removed since it was read
        let waiting = [State::Waiting];
        if !matches!(
            store::shift(&self.db(), lora.id, &waiting, State::Fetching, now()),
            Ok(true)
        ) {
            return;
        }
        self.set_fetching(Some((lora.id, 0)));
        let to = models.join(&lora.file);

        let key = if civitai::takes_key(&lora.url) {
            store::key(&self.db()).ok().flatten()
        } else {
            None
        };
        let known = fetch::Known {
            url: &lora.url,
            sha256: &lora.sha256,
            size: lora.size,
        };
        let made = match to.parent() {
            Some(folder) => std::fs::create_dir_all(folder)
                .map_err(|error| format!("{}: {error}", folder.display())),
            None => Ok(()),
        };
        let result = match made {
            // a LoRA kept by an earlier version may name another site
            Ok(()) if self.shared.sites.site(&lora.url).is_none() => {
                Err("its file is not at Civitai".to_owned())
            }
            Ok(()) => {
                fetch::fetch(
                    &self.shared.http,
                    known,
                    &to,
                    key.as_deref(),
                    &self.shared.stop,
                    |done| {
                        self.set_fetching(Some((lora.id, done)));
                    },
                )
                .await
            }
            Err(error) => Err(error),
        };
        self.set_fetching(None);
        let (state, error) = match &result {
            Ok(()) => (State::Ready, None),
            Err(error) if error == fetch::STOPPED => (State::Stopped, None),
            Err(error) => (State::Failed, Some(error.as_str())),
        };
        match store::stand(&self.db(), lora.id, state, error, now()) {
            Ok(true) => tracing::info!(lora = lora.id, ?state, error, "a LoRA was fetched"),
            // deleted while it was fetched
            Ok(false) => remove_files(&to),
            Err(error) => {
                tracing::error!(lora = lora.id, ?error, "the fetch of a LoRA was not noted");
            }
        }
    }
}

/// Removes the file at `to`, and its part.
fn remove_files(to: &Path) {
    for path in [fetch::part(to), to.to_owned()] {
        let _ = std::fs::remove_file(path);
    }
}

/// Why `lora` cannot be drawn with by a model of `family`, if it cannot.
#[must_use]
pub fn problem(lora: &Lora, family: Family) -> Option<Problem> {
    if lora.state != State::Ready {
        Some(Problem::NotReady)
    } else if lora.family.is_none() {
        Some(Problem::Undecided)
    } else if lora.family != Some(family) {
        Some(Problem::OtherFamily)
    } else {
        None
    }
}

/// Why a gacha of a model of `family` is refused for the LoRAs `items` name, if it is: of
/// those that cannot be drawn with, the first.
#[must_use]
pub fn refusal(items: &[Item], family: Family) -> Option<String> {
    items.iter().find_map(|item| {
        let why = match item.problem? {
            Problem::Missing => "no LoRA is named so".to_owned(),
            Problem::NotReady => "its file is not fetched yet".to_owned(),
            Problem::Undecided => {
                "its family is not known: choose it (PATCH /api/loras/{id})".to_owned()
            }
            Problem::OtherFamily => {
                format!(
                    "it is made for another family than the model's, {}",
                    store::word(family)
                )
            }
            Problem::Strength => format!(
                "its strength {} is not from -{most} to {most}",
                prompt::short(item.strength.unwrap_or_default()),
                most = prompt::short(store::STRENGTH_MOST)
            ),
        };
        Some(format!(
            "LoRA `{}`: {why}",
            item.name.as_deref().unwrap_or_default()
        ))
    })
}

/// What a prompt is written with when `lora` is chosen: the LoRA at its strength, and its
/// trained words.
#[must_use]
pub fn insert(lora: &Lora) -> String {
    std::iter::once(format!(
        "<lora:{}:{}>",
        lora.name,
        prompt::short(lora.strength)
    ))
    .chain(lora.trained_words.iter().map(|word| prompt::quote(word)))
    .collect::<Vec<_>>()
    .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use civitai::{Download, Version};

    fn version(id: u64, base_model: &str) -> Version {
        Version {
            model: 100,
            id,
            title: format!("Sample Style {id}"),
            name: "v1".into(),
            base_model: base_model.into(),
            trained_words: vec!["sample style".into(), "soft light".into()],
            file: Download {
                name: "sample.safetensors".into(),
                url: format!("https://civitai.com/api/download/models/{id}"),
                sha256: "ab".repeat(32),
                size: 2560,
            },
            images: vec![
                Image {
                    url: "https://image.example/a.jpeg".into(),
                    level: 8,
                },
                Image {
                    url: "https://image.example/b.jpeg".into(),
                    level: 1,
                },
            ],
        }
    }

    /// LoRAs named `sea` (SDXL, fetched), `rain` (SDXL, waiting), `odd` (fetched, of no family
    /// known) and `mist` (Anima, fetched).
    fn loras(on: bool) -> Loras {
        let conn = crate::db::memory();
        for (id, name, base, ready) in [
            (1, "sea", "Illustrious", true),
            (2, "rain", "Pony", false),
            (3, "odd", "SD 1.5", true),
            (4, "mist", "Anima", true),
        ] {
            let lora = store::add(
                &conn,
                &version(id, base),
                "https://civitai.com",
                name,
                civitai::family_of(base),
                1,
            )
            .unwrap();
            if ready {
                store::stand(&conn, lora.id, State::Ready, None, 2).unwrap();
            }
        }
        Loras::new(conn, Some(PathBuf::from("models")), on).unwrap()
    }

    /// A LoRA an item names as it was told of it: its name, strength and problem.
    type Told = (String, Option<f64>, Option<Problem>);

    fn checked(loras: &Loras, prompt: &str, family: Family) -> (Vec<Told>, Vec<Used>) {
        let mut items = prompt::items(prompt::parse(prompt), |_| None);
        let used = loras.check(&mut items, family).unwrap();
        let told = items
            .into_iter()
            .filter(|item| item.kind == Is::Lora)
            .map(|item| (item.name.unwrap_or_default(), item.strength, item.problem))
            .collect();
        (told, used)
    }

    #[test]
    fn a_lora_of_the_family_fetched_is_drawn_at_the_strength_told_or_its_own() {
        let loras = loras(false);
        let (told, used) = checked(&loras, "a lighthouse, <lora:SEA:0.6>", Family::Sdxl);
        assert_eq!(told, [("SEA".to_owned(), Some(0.6), None)]);
        assert_eq!(
            (used[0].name.as_str(), used[0].strength, used.len()),
            ("sea", 0.6, 1)
        );
        assert!(
            used[0].file.starts_with("loras/image-desk/")
                && used[0].file.ends_with("/civitai-1.safetensors"),
            "the file it was installed as: {}",
            used[0].file
        );
        let (told, _) = checked(&loras, "<lora:sea>", Family::Sdxl);
        assert_eq!(told[0].1, Some(store::STRENGTH));
    }

    #[test]
    fn a_lora_not_there_not_fetched_of_no_family_or_of_another_is_told_why() {
        let loras = loras(false);
        let (told, used) = checked(
            &loras,
            "<lora:gone>, <lora:rain>, <lora:odd>, <lora:mist:0.5>",
            Family::Sdxl,
        );
        let problems: Vec<Option<Problem>> = told.iter().map(|(_, _, problem)| *problem).collect();
        assert_eq!(
            problems,
            [
                Some(Problem::Missing),
                Some(Problem::NotReady),
                Some(Problem::Undecided),
                Some(Problem::OtherFamily)
            ]
        );
        assert!(used.is_empty());
        let (told, used) = checked(&loras, "<lora:mist:0.5>", Family::Anima);
        assert_eq!((told[0].2, used.len()), (None, 1));
    }

    #[test]
    fn a_strength_beyond_what_a_lora_takes_is_told_and_refused() {
        let loras = loras(false);
        for (prompt, problem) in [
            ("<lora:sea:5>", None),
            ("<lora:sea:-5>", None),
            ("<lora:sea:5.5>", Some(Problem::Strength)),
            ("<lora:sea:-12>", Some(Problem::Strength)),
        ] {
            let (told, used) = checked(&loras, prompt, Family::Sdxl);
            assert_eq!(
                (told[0].2, used.len()),
                (problem, usize::from(problem.is_none())),
                "{prompt}"
            );
        }
        let mut items = prompt::items(prompt::parse("<lora:sea:7>"), |_| None);
        loras.check(&mut items, Family::Sdxl).unwrap();
        assert_eq!(
            refusal(&items, Family::Sdxl).as_deref(),
            Some("LoRA `sea`: its strength 7 is not from -5 to 5")
        );
        let told = serde_json::to_value(&items[0]).unwrap();
        assert_eq!(told["problem"], "strength");
    }

    #[test]
    fn a_gacha_is_refused_for_the_first_lora_that_cannot_be_drawn_with() {
        let loras = loras(false);
        let refused = |prompt: &str, family| {
            let mut items = prompt::items(prompt::parse(prompt), |_| None);
            loras.check(&mut items, family).unwrap();
            refusal(&items, family)
        };
        assert_eq!(refused("a lighthouse, <lora:sea>", Family::Sdxl), None);
        assert_eq!(
            refused("<lora:sea>, <lora:mist>, <lora:gone>", Family::Sdxl).as_deref(),
            Some("LoRA `mist`: it is made for another family than the model's, sdxl")
        );
        assert_eq!(
            refused("<lora:gone>", Family::Sdxl).as_deref(),
            Some("LoRA `gone`: no LoRA is named so")
        );
        assert!(
            refused("<lora:rain>", Family::Sdxl)
                .unwrap()
                .contains("not fetched")
        );
        assert!(
            refused("<lora:odd>", Family::Sdxl)
                .unwrap()
                .contains("family is not known")
        );
    }

    #[test]
    fn a_completion_finds_the_loras_of_the_family_fetched_by_name_or_title() {
        let loras = loras(false);
        let names = |typed: &str, family| -> Vec<String> {
            loras
                .suggest(typed, family)
                .unwrap()
                .into_iter()
                .map(|found| found.name)
                .collect()
        };
        assert_eq!(names("se", Family::Sdxl), ["sea"]);
        assert_eq!(names("style", Family::Sdxl), ["sea"], "a word of its title");
        assert!(names("rain", Family::Sdxl).is_empty(), "not fetched");
        assert!(names("odd", Family::Sdxl).is_empty(), "of no family known");
        assert_eq!(names("mi", Family::Anima), ["mist"]);
        assert!(names("mi", Family::Sdxl).is_empty());
        let found = &loras.suggest("sea", Family::Sdxl).unwrap()[0];
        assert_eq!(found.insert, "<lora:sea:1>, sample style, soft light");
        assert_eq!(serde_json::to_value(found).unwrap()["kind"], "lora");
    }

    #[test]
    fn the_preview_is_for_all_ages_unless_the_restricted_categories_are_on() {
        let level = |on| {
            loras(on).list(None).unwrap()[0]
                .preview
                .clone()
                .map(|image| image.level)
        };
        assert_eq!(level(false), Some(civitai::ALL_AGES));
        assert_eq!(level(true), Some(8));
    }

    #[test]
    fn the_loras_are_listed_by_family_with_where_their_publisher_shows_them() {
        let loras = loras(false);
        let names: Vec<String> = loras
            .list(Some(Family::Sdxl))
            .unwrap()
            .into_iter()
            .map(|view| view.name)
            .collect();
        assert_eq!(names, ["rain", "sea"]);
        let sea = loras.get(names.len().try_into().unwrap()).unwrap();
        assert_eq!(sea.page, "https://civitai.com/models/100?modelVersionId=2");
        assert_eq!(loras.list(None).unwrap().len(), 4);
    }

    #[tokio::test]
    async fn no_lora_is_installed_without_a_models_folder() {
        let loras = Loras::new(crate::db::memory(), None, false).unwrap();
        assert!(!loras.installs());
        let asked = Asked {
            source: "12345".into(),
            ..Asked::default()
        };
        let error = loras.add(&asked).await.unwrap_err();
        assert!(
            matches!(&error, Refused::Conflict(why) if why.contains("comfyui_models")),
            "{error:?}"
        );
    }

    #[test]
    fn the_key_is_told_only_as_whether_there_is_one() {
        let loras = loras(false);
        assert!(!loras.has_key().unwrap());
        loras.set_key(Some("secret")).unwrap();
        assert!(loras.has_key().unwrap());
        let told = serde_json::to_string(&loras.list(None).unwrap()).unwrap();
        assert!(!told.contains("secret"));
        loras.set_key(None).unwrap();
        assert!(!loras.has_key().unwrap());
    }

    #[test]
    fn a_preview_is_told_by_how_its_bytes_begin() {
        assert_eq!(picture_kind(b"\x89PNG\r\n\x1a\nrest"), Some("image/png"));
        assert_eq!(picture_kind(b"\xff\xd8\xff\xe0rest"), Some("image/jpeg"));
        assert_eq!(picture_kind(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(picture_kind(b"GIF89a"), Some("image/gif"));
        assert_eq!(picture_kind(b"<html>not a picture</html>"), None);
        assert_eq!(picture_kind(b"\0\0\0\x18ftypmp42"), None, "a video");
    }

    /// Spawns a disallowed internal listener and an allowed stand-in server with redirect routes.
    fn start_preview_redirect_fixture() -> (String, Arc<std::sync::atomic::AtomicUsize>, Vec<u8>) {
        use std::io::{BufRead as _, BufReader, Write as _};
        use std::net::TcpListener;
        use std::sync::atomic::AtomicUsize;

        let evil = TcpListener::bind("127.0.0.1:0").unwrap();
        let evil_addr = evil.local_addr().unwrap();
        let evil_hits = Arc::new(AtomicUsize::new(0));
        let evil_hits_ref = Arc::clone(&evil_hits);
        std::thread::spawn(move || {
            for mut stream in evil.incoming().flatten() {
                evil_hits_ref.fetch_add(1, Ordering::SeqCst);
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 8\r\nConnection: close\r\n\r\n\x89PNG\r\n\x1a\n",
                );
            }
        });

        let allowed = TcpListener::bind("127.0.0.1:0").unwrap();
        let allowed_base = format!("http://{}", allowed.local_addr().unwrap());
        let evil_url = format!("http://{evil_addr}/secret.png");
        let png = b"\x89PNG\r\n\x1a\nok".to_vec();
        let png_ref = png.clone();
        std::thread::spawn(move || {
            for mut stream in allowed.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    continue;
                }
                let path = line.split_whitespace().nth(1).unwrap_or("/");
                let redirect = |loc: &str| {
                    format!(
                        "HTTP/1.1 302 Found\r\nLocation: {loc}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                };
                match path {
                    "/to-evil" => {
                        let _ = stream.write_all(redirect(&evil_url).as_bytes());
                    }
                    "/to-userinfo" => {
                        let _ = stream.write_all(
                            redirect("https://:secret@image.civitai.com/a.png").as_bytes(),
                        );
                    }
                    "/to-same" => {
                        let _ = stream.write_all(redirect("/ok.png").as_bytes());
                    }
                    "/ok.png" => {
                        let _ = write!(
                            stream,
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            png_ref.len()
                        );
                        let _ = stream.write_all(&png_ref);
                    }
                    _ => {
                        let _ = stream.write_all(
                            b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                    }
                }
            }
        });
        (allowed_base, evil_hits, png)
    }

    #[tokio::test]
    async fn preview_redirect_policy_blocks_disallowed_hosts_and_follows_allowed_hops() {
        let (allowed_base, evil_hits, png) = start_preview_redirect_fixture();
        let sites = civitai::Sites::civitai().and(&allowed_base);
        let preview_http = fetch::client_with_redirect(preview_redirect_policy(sites.clone()))
            .expect("preview client");
        let loras = Loras {
            shared: Arc::new(Shared {
                db: Mutex::new(crate::db::memory()),
                models: None,
                on: false,
                http: fetch::client().unwrap(),
                preview_http,
                fetching: Mutex::new(None),
                stop: AtomicBool::new(false),
                wake: Notify::new(),
                sites,
            }),
        };

        let (kind, body) = loras
            .search_preview(&format!("{allowed_base}/to-same"))
            .await
            .expect("same-origin redirect should be followed");
        assert_eq!(kind, "image/png");
        assert_eq!(body, png);

        for blocked in [
            format!("{allowed_base}/to-evil"),
            format!("{allowed_base}/to-userinfo"),
        ] {
            let err = loras
                .search_preview(&blocked)
                .await
                .expect_err("disallowed redirect must fail");
            assert!(
                matches!(err, SearchError::Upstream(ref msg) if msg == "プレビュー画像の取得に失敗しました。"),
                "{blocked}: {err:?}"
            );
        }
        assert_eq!(
            evil_hits.load(Ordering::SeqCst),
            0,
            "disallowed redirect target must never be contacted"
        );

        let err = loras
            .search_preview("https://:secret@image.civitai.com/a.png")
            .await
            .expect_err("password-only userinfo must be rejected");
        assert!(
            matches!(err, SearchError::Bad(ref msg) if msg == "許可されていない画像 URL です。"),
            "{err:?}"
        );
    }
}
