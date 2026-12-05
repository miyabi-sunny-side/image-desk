//! The routes of the LoRAs, under `/api/loras`, and of the key of Civitai, under
//! `/api/civitai`. The key is never told: only whether there is one.
use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post, put},
};
use image_desk_catalog::Family;
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use super::{
    Asked, SearchError, SearchQuery, View,
    store::{Changes, Chosen},
};
use crate::Desk;
use crate::api::{Asking, Failure, Id, unreadable};

pub fn routes() -> Router<Desk> {
    Router::new()
        .route("/loras", get(list).post(add))
        .route("/loras/search", get(search))
        .route("/loras/search/preview", get(search_preview))
        .route("/loras/{id}", get(lora).patch(change).delete(delete))
        .route("/loras/{id}/cancel", post(cancel))
        .route("/loras/{id}/fetch", post(resume))
        .route("/loras/{id}/preview", get(preview))
        .route("/civitai", get(civitai))
        .route("/civitai/key", put(set_key).delete(delete_key))
}

impl IntoResponse for SearchError {
    fn into_response(self) -> Response {
        match self {
            Self::Bad(error) => {
                (StatusCode::BAD_REQUEST, Json(json!({ "error": error }))).into_response()
            }
            Self::Unauthorized(status, error) => {
                (status, Json(json!({ "error": error, "needs_key": true }))).into_response()
            }
            Self::RateLimited(error) => (
                StatusCode::TOO_MANY_REQUESTS,
                Json(json!({ "error": error })),
            )
                .into_response(),
            Self::Upstream(error) => {
                (StatusCode::BAD_GATEWAY, Json(json!({ "error": error }))).into_response()
            }
            Self::Internal(detail) => {
                tracing::error!(%detail, "the LoRA search failed");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": "サーバー内部でエラーが発生しました。" })),
                )
                    .into_response()
            }
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Searching {
    site: Option<String>,
    q: Option<String>,
    base_model: Option<String>,
    sort: Option<String>,
    cursor: Option<String>,
    limit: Option<u32>,
}

/// `GET /api/loras/search`: searches LoRAs on Civitai / Civitai.red.
async fn search(
    State(desk): State<Desk>,
    Asking(asking): Asking<Searching>,
) -> Result<Response, Response> {
    let query = SearchQuery {
        site: asking.site,
        q: asking.q,
        base_model: asking.base_model,
        sort: asking.sort,
        cursor: asking.cursor,
        limit: asking.limit,
    };
    let answer = desk
        .loras
        .search(&query)
        .await
        .map_err(IntoResponse::into_response)?;
    Ok(Json(answer).into_response())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SearchPreview {
    url: String,
}

/// `GET /api/loras/search/preview?url=`: proxies a Civitai search thumbnail with SSRF defense.
async fn search_preview(
    State(desk): State<Desk>,
    Asking(asking): Asking<SearchPreview>,
) -> Result<Response, Response> {
    let (kind, bytes) = desk
        .loras
        .search_preview(&asking.url)
        .await
        .map_err(IntoResponse::into_response)?;
    Ok((
        [
            (header::CONTENT_TYPE, kind),
            (header::CACHE_CONTROL, "private, max-age=3600".to_owned()),
        ],
        bytes,
    )
        .into_response())
}

/// `GET /api/loras/{id}/preview`: the preview of a LoRA, fetched from Civitai by the desk, so
/// that the page asks no other site.
async fn preview(State(desk): State<Desk>, Id(id): Id) -> Result<Response, Failure> {
    let (kind, bytes) = desk.loras.preview(id).await?;
    Ok((
        [
            (header::CONTENT_TYPE, kind),
            (header::CACHE_CONTROL, "private, max-age=86400".to_owned()),
        ],
        bytes,
    )
        .into_response())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OfFamily {
    family: Option<Family>,
}

/// `GET /api/loras?family=`: the LoRAs, the last added first, and whether they can be
/// installed.
async fn list(
    State(desk): State<Desk>,
    Asking(of): Asking<OfFamily>,
) -> Result<Json<Value>, Failure> {
    Ok(Json(json!({
        "installs": desk.loras.installs(),
        "loras": desk.loras.list(of.family)?,
    })))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Adding {
    source: String,
    version: Option<u64>,
    name: Option<String>,
}

/// `POST /api/loras`: installs the LoRA of a model of Civitai, by its address or number; it
/// is fetched after those asked for before.
async fn add(
    State(desk): State<Desk>,
    adding: Result<Json<Adding>, JsonRejection>,
) -> Result<(StatusCode, Json<View>), Failure> {
    let Json(adding) = adding.map_err(|rejection| unreadable(&rejection))?;
    let asked = Asked {
        source: adding.source,
        version: adding.version,
        name: adding.name,
    };
    Ok((StatusCode::CREATED, Json(desk.loras.add(&asked).await?)))
}

async fn lora(State(desk): State<Desk>, Id(id): Id) -> Result<Json<View>, Failure> {
    Ok(Json(desk.loras.get(id)?))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Changing {
    name: Option<String>,
    strength: Option<f64>,
    trained_words: Option<Vec<String>>,
    /// `null` leaves the family undecided.
    #[serde(default, deserialize_with = "given")]
    family: Option<Chosen>,
}

/// A field given, which may be `null`.
fn given<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    T::deserialize(deserializer).map(Some)
}

/// `PATCH /api/loras/{id}`: changes the name, the strength, the trained words or the family
/// of a LoRA.
async fn change(
    State(desk): State<Desk>,
    Id(id): Id,
    changing: Result<Json<Changing>, JsonRejection>,
) -> Result<Json<View>, Failure> {
    let Json(changing) = changing.map_err(|rejection| unreadable(&rejection))?;
    let changes = Changes {
        name: changing.name,
        strength: changing.strength,
        trained_words: changing.trained_words,
        family: changing.family,
    };
    Ok(Json(desk.loras.change(id, &changes)?))
}

/// `DELETE /api/loras/{id}`: removes a LoRA with its file, stopping its fetch first.
async fn delete(State(desk): State<Desk>, Id(id): Id) -> Result<StatusCode, Failure> {
    desk.loras.delete(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/loras/{id}/cancel`: stops the fetch of a LoRA; what came is kept.
async fn cancel(State(desk): State<Desk>, Id(id): Id) -> Result<Json<View>, Failure> {
    Ok(Json(desk.loras.cancel(id)?))
}

/// `POST /api/loras/{id}/fetch`: fetches a LoRA stopped or failed again, from where it was.
async fn resume(State(desk): State<Desk>, Id(id): Id) -> Result<Json<View>, Failure> {
    Ok(Json(desk.loras.resume(id)?))
}

/// `GET /api/civitai`: whether the user gave the key of Civitai.
async fn civitai(State(desk): State<Desk>) -> Result<Json<Value>, Failure> {
    Ok(Json(json!({ "key": desk.loras.has_key()? })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Key {
    key: String,
}

/// `PUT /api/civitai/key`: keeps the key of Civitai, which is sent to Civitai alone.
async fn set_key(
    State(desk): State<Desk>,
    key: Result<Json<Key>, JsonRejection>,
) -> Result<StatusCode, Failure> {
    // the rejection of a body is told without what the body held
    let Json(key) = key.map_err(|_| {
        Failure(
            StatusCode::BAD_REQUEST,
            "give {\"key\": \"...\"}".to_owned(),
        )
    })?;
    desk.loras.set_key(Some(&key.key))?;
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /api/civitai/key`: lets the key of Civitai go.
async fn delete_key(State(desk): State<Desk>) -> Result<StatusCode, Failure> {
    desk.loras.set_key(None)?;
    Ok(StatusCode::NO_CONTENT)
}
