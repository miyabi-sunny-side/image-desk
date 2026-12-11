//! The routes of the gachas, their candidates, the shelf of finished pictures (those of the
//! gachas, of the edits and those brought), the edits and the queue, under `/api`. Errors are
//! told as `{"error": "..."}`.
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, FromRequestParts, Path, Query, State, rejection::JsonRejection},
    http::{StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
    routing::{delete, get, post},
};
use image_desk_catalog::{Family, Operation};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::json;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::Desk;
use crate::hold;
use crate::jobs::{Size, Status, Unheld};
use crate::loras;
use crate::orders::{
    self, Asked, EditAsked, Img2ImgAsked, InpaintAsked, Recipe, Rendered, ToolAsked,
};
use crate::prompt::{self, Item};
use crate::queue::Kind;
use crate::store::{EditView, FinalView, GachaView, Made, Refused};

/// How many gachas or finished pictures a list holds when it is not told, and at most.
const PAGE: u32 = 20;
const PAGE_MAX: u32 = 100;
/// How long `GET /api/queue?after=` waits for a change before it answers as things are.
const LONG_POLL: Duration = Duration::from_secs(25);

pub fn routes() -> Router<Desk> {
    Router::new()
        .route("/gachas", get(gachas).post(add_gacha))
        .route("/gachas/{id}", get(gacha).delete(delete_gacha))
        .route("/gachas/{id}/cancel", post(cancel_gacha))
        .route("/candidates/{id}/picture", get(candidate_picture))
        .route("/finals", get(finals).post(add_final))
        .route("/finals/{id}", get(final_view).delete(delete_final))
        .route("/finals/{id}/cancel", post(cancel_final))
        .route("/finals/{id}/picture", get(final_picture))
        .route("/finals/{id}/small", get(final_small))
        .route("/edits", post(add_edit))
        .route("/edits/many", post(add_edits))
        .route("/img2img", post(add_img2img))
        .route("/upscales", post(add_upscale))
        .route("/cutouts", post(add_cutout))
        .route("/edits/{id}", get(edit_view))
        .route(
            "/imports",
            post(import).layer(DefaultBodyLimit::max(IMPORT_MOST)),
        )
        .route(
            "/control-images",
            post(add_control_image).layer(DefaultBodyLimit::max(CONTROL_IMAGE_MOST)),
        )
        .route(
            "/control-images/{id}",
            get(control_image).delete(delete_control_image),
        )
        .route(
            "/inpaints",
            post(add_inpaint).layer(DefaultBodyLimit::max(IMPORT_MOST)),
        )
        .route("/queue", get(queue))
        .route("/hold", get(standing).put(hold_queue).delete(resume_queue))
        .route("/prompts/preview", post(preview))
        .route("/prompts/convert", post(convert))
        .route("/history", get(history))
        .route("/history/{id}", delete(delete_history))
}

/// An error, told with its status.
#[derive(Debug)]
pub(crate) struct Failure(pub(crate) StatusCode, pub(crate) String);

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        (self.0, Json(json!({"error": self.1}))).into_response()
    }
}

impl From<Refused> for Failure {
    fn from(refused: Refused) -> Self {
        match refused {
            Refused::NotFound(why) => Self(StatusCode::NOT_FOUND, why),
            Refused::Conflict(why) => Self(StatusCode::CONFLICT, why),
            Refused::Failed(why) => {
                tracing::error!(%why, "the jobs failed");
                Self(StatusCode::INTERNAL_SERVER_ERROR, why)
            }
        }
    }
}

pub(crate) fn bad(why: impl Into<String>) -> Failure {
    Failure(StatusCode::BAD_REQUEST, why.into())
}

/// A body that is no JSON of the form asked for.
pub(crate) fn unreadable(rejection: &JsonRejection) -> Failure {
    bad(plain(&rejection.body_text()))
}

/// `whole`, why axum refused a query or a body as serde told it, in the words of the other
/// refusals: the field, and what is wrong with it; `the request` when serde names no field.
fn plain(whole: &str) -> String {
    let mut why = whole;
    for told in [
        "Failed to deserialize query string: ",
        "Failed to deserialize the JSON body into the target type: ",
        "Failed to parse the request body as JSON: ",
    ] {
        why = why.strip_prefix(told).unwrap_or(why);
    }
    // where in the body, which a page or a program has no use for
    if let Some((before, at)) = why.rsplit_once(" at line ")
        && at.contains(" column ")
    {
        why = before;
    }
    // the path of the field serde found it at, when it tells one
    let (path, why) = match why.split_once(": ") {
        Some((path, rest))
            if !path.is_empty()
                && path
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_.[]".contains(c)) =>
        {
            (Some(path), rest)
        }
        _ => (None, why),
    };
    let quoted = |text: &str| -> Option<(String, String)> {
        let inside = text.strip_prefix('`')?;
        let (name, rest) = inside.split_once('`')?;
        Some((name.to_owned(), rest.to_owned()))
    };
    if let Some((field, _)) = why.strip_prefix("missing field ").and_then(quoted) {
        return format!("{field}: it is missing");
    }
    if let Some((field, _)) = why.strip_prefix("duplicate field ").and_then(quoted) {
        return format!("{field}: it is given twice");
    }
    if let Some((field, rest)) = why.strip_prefix("unknown field ").and_then(quoted) {
        let fields = rest
            .trim_start_matches(", expected one of ")
            .trim_start_matches(", expected ")
            .replace('`', "");
        return if fields.starts_with(", there are no fields") || fields.is_empty() {
            format!("{field}: there is no such field")
        } else {
            format!("{field}: there is no such field (the fields are {fields})")
        };
    }
    format!("{}: {why}", path.unwrap_or("the request"))
}

/// The id in the path of a route, refused as other errors are when it is no number.
pub(crate) struct Id(pub(crate) i64);

impl<S: Send + Sync> FromRequestParts<S> for Id {
    type Rejection = Failure;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Failure> {
        Path::<i64>::from_request_parts(parts, state)
            .await
            .map(|Path(id)| Self(id))
            .map_err(|rejection| bad(rejection.body_text()))
    }
}

/// The query of a request, refused as other errors are when it is not of the form asked for.
pub(crate) struct Asking<T>(pub(crate) T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequestParts<S> for Asking<T> {
    type Rejection = Failure;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Failure> {
        Query::<T>::from_request_parts(parts, state)
            .await
            .map(|Query(query)| Self(query))
            .map_err(|rejection| bad(plain(&rejection.body_text())))
    }
}

/// A number no one can guess, to choose a seed with.
pub(crate) fn random() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    hasher.write_u128(now.as_nanos());
    hasher.finish()
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Page {
    /// The id the list goes on below.
    before: Option<i64>,
    limit: Option<u32>,
}

impl Page {
    fn limit(&self) -> u32 {
        self.limit.unwrap_or(PAGE).clamp(1, PAGE_MAX)
    }
}

/// The items of `text`, the LoRAs among them seen to for a model of `family`, and what the
/// model is sent with the LoRAs it is drawn with.
fn rendered(
    desk: &Desk,
    text: &str,
    family: Family,
) -> Result<(Vec<Item>, Rendered), crate::tags::lookup::Refused> {
    if family == Family::Ideogram46 && prompt::is_structured_json(text) {
        let normalized = prompt::picture_tags(text.trim(), prompt::Pictures::PlainImage);
        let item = Item {
            kind: prompt::Is::Text,
            text: normalized.clone(),
            name: None,
            kind_of_tag: None,
            weight: 1.0,
            newline: false,
            strength: None,
            problem: None,
            alias_of: None,
        };
        return Ok((
            vec![item],
            Rendered {
                text: normalized,
                loras: Vec::new(),
            },
        ));
    }
    let mut items = desk.tags.items(text)?;
    let loras = desk.loras.check(&mut items, family)?;
    let text = prompt::format(&items, family);
    Ok((items, Rendered { text, loras }))
}

/// `POST /api/gachas`: draws a gacha of the model and the prompts asked for, with a candidate
/// for each seed. A model whose files `ComfyUI` says it lacks is refused; when it cannot say,
/// the gacha waits for it.
async fn add_gacha(
    State(desk): State<Desk>,
    asked: Result<Json<Asked>, JsonRejection>,
) -> Result<(StatusCode, Json<GachaView>), Failure> {
    let Json(asked) = asked.map_err(|rejection| unreadable(&rejection))?;
    let pose_id = asked.pose_id;
    let apply_pose_tags = asked.apply_pose_tags;
    let (mut recipe, seeds) =
        orders::gacha(&desk.catalog, asked, random(), &writer(&desk)).map_err(bad)?;
    apply_pose_tags_to_recipe(&desk, &mut recipe, pose_id, apply_pose_tags)?;
    lacking(&desk, &recipe).await?;
    let view = desk.jobs.add_gacha(&recipe, &seeds)?;
    Ok((StatusCode::CREATED, Json(view)))
}

/// Resolves auxiliary pose tags for SDXL requests when `pose_id` is provided and
/// `apply_pose_tags` is enabled, returning 404 when the referenced pose does not exist.
fn resolve_pose_tags(
    desk: &Desk,
    family: Option<Family>,
    pose_id: Option<i64>,
    apply_pose_tags: bool,
) -> Result<Option<String>, Failure> {
    let Some(pid) = pose_id else {
        return Ok(None);
    };
    if family != Some(Family::Sdxl) || !apply_pose_tags {
        return Ok(None);
    }
    let pose = desk.jobs.pose(pid)?.ok_or_else(|| {
        Failure(
            StatusCode::NOT_FOUND,
            format!("pose_id: there is no pose {pid}"),
        )
    })?;
    if pose.tags.trim().is_empty() {
        return Ok(None);
    }
    Ok(Some(pose.tags))
}

/// Appends the referenced pose's auxiliary tags to `recipe.sent.positive` when `recipe` is SDXL
/// and `apply_pose_tags` is enabled, deduplicating against existing tags.
fn apply_pose_tags_to_recipe(
    desk: &Desk,
    recipe: &mut Recipe,
    pose_id: Option<i64>,
    apply_pose_tags: bool,
) -> Result<(), Failure> {
    let Some(pose_tags) = resolve_pose_tags(desk, recipe.family, pose_id, apply_pose_tags)? else {
        return Ok(());
    };
    let merged = prompt::merge_tags(&recipe.positive, &pose_tags);
    let rendered = writer(desk)(&merged, Family::Sdxl).map_err(bad)?;
    recipe.sent.positive = rendered.text;
    for used in rendered.loras {
        if !recipe.loras.iter().any(|known| known.name == used.name) {
            recipe.loras.push(used);
        }
    }
    Ok(())
}

/// What writes a prompt as a family of models is sent it, refusing a LoRA that cannot be drawn
/// with.
pub(crate) fn writer(desk: &Desk) -> impl Fn(&str, Family) -> Result<Rendered, String> + '_ {
    move |text: &str, family| {
        let (items, rendered) = rendered(desk, text, family)
            .map_err(|error| format!("the prompt could not be written: {error:?}"))?;
        loras::refusal(&items, family).map_or(Ok(rendered), Err)
    }
}

/// Refuses `recipe` when `ComfyUI` tells that it lacks a file or required nodes it is drawn
/// with; when it cannot tell, the pictures wait for it.
pub(crate) async fn lacking(desk: &Desk, recipe: &Recipe) -> Result<(), Failure> {
    if let Some(model) = desk.catalog.model(&recipe.model)
        && let Ok(installed) = desk
            .comfyui
            .installed(recipe.all_files(model, &desk.catalog))
            .await
    {
        let missing = recipe.missing_all(model, &desk.catalog, |path| installed.has(path));
        if !missing.is_empty() {
            return Err(bad(format!(
                "model: ComfyUI does not have {}",
                missing.join(", ")
            )));
        }
        if model.family == Family::Ideogram46
            && let Ok(support) = desk.comfyui.ideogram46_support().await
        {
            let needs_mp = recipe.edit_options.use_magic_prompt()
                && !prompt::is_structured_json(&recipe.sent.positive)
                && model
                    .magic_prompt_lora()
                    .is_some_and(|used| !used.optional || installed.has(&used.path));
            let missing_nodes = support.missing_reasons(needs_mp);
            if !missing_nodes.is_empty() {
                return Err(Failure(
                    StatusCode::CONFLICT,
                    format!(
                        "ComfyUI lacks the nodes ideogram-4.6 requires (ComfyUI v0.48+): {}",
                        missing_nodes.join(", ")
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// `POST /api/edits`: has an edit model make finished pictures from pictures of the shelf (or
/// from words alone), one for each seed.
async fn add_edit(
    State(desk): State<Desk>,
    asked: Result<Json<EditAsked>, JsonRejection>,
) -> Result<(StatusCode, Json<EditView>), Failure> {
    let Json(asked) = asked.map_err(|rejection| unreadable(&rejection))?;
    // the pictures made have the shape of the first
    let first = match asked.inputs.first() {
        Some(id) => Some(desk.jobs.size(*id)?),
        None => None,
    };
    let (recipe, seeds) =
        orders::edit(&desk.catalog, asked, random(), &writer(&desk), first).map_err(bad)?;
    lacking(&desk, &recipe).await?;
    let view = desk.jobs.add_edit(&recipe, &seeds)?;
    Ok((StatusCode::CREATED, Json(view)))
}

/// The most models one edit is asked of at once.
const MODELS_MOST: usize = 8;

/// The same edit asked of several models at once.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ManyAsked {
    models: Vec<String>,
    #[serde(default)]
    inputs: Vec<i64>,
    prompt: String,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
    count: u32,
    #[serde(default)]
    seed: Option<u64>,
    #[serde(default)]
    magic_prompt: Option<bool>,
    #[serde(default)]
    snapback: Option<bool>,
}

/// `POST /api/edits/many`: has each of several models that edit pictures make the same edit,
/// from the same pictures, prompt and seeds, so that what they made can be laid side by side.
/// Every model is checked before any edit is asked for; the edits are asked for together.
async fn add_edits(
    State(desk): State<Desk>,
    asked: Result<Json<ManyAsked>, JsonRejection>,
) -> Result<(StatusCode, Json<serde_json::Value>), Failure> {
    let Json(asked) = asked.map_err(|rejection| unreadable(&rejection))?;
    if asked.models.is_empty() || asked.models.len() > MODELS_MOST {
        return Err(bad(format!(
            "models: from 1 to {MODELS_MOST} models, not {}",
            asked.models.len()
        )));
    }
    if let Some(twice) = asked
        .models
        .iter()
        .enumerate()
        .find_map(|(at, model)| asked.models[..at].contains(model).then_some(model))
    {
        return Err(bad(format!("models: `{twice}` is given twice")));
    }
    let first = match asked.inputs.first() {
        Some(id) => Some(desk.jobs.size(*id)?),
        None => None,
    };
    // one seed for all, chosen once
    let seed = Some(
        asked
            .seed
            .unwrap_or_else(|| random() % (orders::SEED_MAX - u64::from(asked.count.max(1)) + 1)),
    );
    let mut made = Vec::with_capacity(asked.models.len());
    for model in &asked.models {
        let one = EditAsked {
            model: model.clone(),
            inputs: asked.inputs.clone(),
            prompt: asked.prompt.clone(),
            width: asked.width,
            height: asked.height,
            count: asked.count,
            seed,
            magic_prompt: asked.magic_prompt,
            snapback: asked.snapback,
        };
        let (recipe, seeds) =
            orders::edit(&desk.catalog, one, random(), &writer(&desk), first).map_err(bad)?;
        lacking(&desk, &recipe).await?;
        made.push((recipe, seeds));
    }
    let edits = desk.jobs.changing(|conn| {
        let tx = conn.transaction()?;
        let mut ids = Vec::with_capacity(made.len());
        for (recipe, seeds) in &made {
            ids.push(crate::store::add_made_in(
                &tx,
                recipe,
                None,
                seeds,
                crate::jobs::now(),
            )?);
        }
        tx.commit()?;
        ids.into_iter()
            .map(|id| {
                crate::store::edit_view(conn, id)?
                    .ok_or_else(|| Refused::Failed(format!("edit {id} is gone")))
            })
            .collect::<Result<Vec<EditView>, Refused>>()
    })?;
    Ok((StatusCode::CREATED, Json(json!({ "edits": edits }))))
}

/// `POST /api/inpaints`: has a model of SDXL draw a finished picture again where a mask paints,
/// once for each seed; what the mask does not paint is kept as it is. Refused while ComfyUI
/// lacks the nodes it is drawn with.
async fn add_inpaint(
    State(desk): State<Desk>,
    asked: Result<Json<InpaintAsked>, JsonRejection>,
) -> Result<(StatusCode, Json<EditView>), Failure> {
    let Json(asked) = asked.map_err(|rejection| unreadable(&rejection))?;
    if let Ok(false) = desk.comfyui.has_nodes(&crate::comfyui::INPAINT_NODES).await {
        return Err(Failure(
            StatusCode::CONFLICT,
            format!(
                "ComfyUI lacks the nodes an inpaint is drawn with ({}): install {}",
                crate::comfyui::INPAINT_NODES.join(", "),
                crate::comfyui::INPAINT_PACKAGE
            ),
        ));
    }
    let size = desk.jobs.size(asked.picture)?;
    let mask = crate::picture::data_url(&asked.mask, MASK_MOST)
        .map_err(|error| bad(format!("mask: {error}")))?;
    crate::picture::mask_checked(&mask, size).map_err(bad)?;
    let (recipe, seeds) =
        orders::inpaint(&desk.catalog, asked, random(), &writer(&desk), size).map_err(bad)?;
    lacking(&desk, &recipe).await?;
    let view = desk.jobs.add_inpaint(&recipe, &mask, &seeds)?;
    Ok((StatusCode::CREATED, Json(view)))
}

/// `POST /api/img2img`: redraws a completed shelf picture with an SDXL model at `denoise`.
async fn add_img2img(
    State(desk): State<Desk>,
    asked: Result<Json<Img2ImgAsked>, JsonRejection>,
) -> Result<(StatusCode, Json<EditView>), Failure> {
    let Json(asked) = asked.map_err(|rejection| unreadable(&rejection))?;
    let pose_id = asked.pose_id;
    let apply_pose_tags = asked.apply_pose_tags;
    let size = desk.jobs.size(asked.picture).map_err(as_picture)?;
    let (mut recipe, seeds) =
        orders::img2img(&desk.catalog, asked, random(), &writer(&desk), size).map_err(bad)?;
    apply_pose_tags_to_recipe(&desk, &mut recipe, pose_id, apply_pose_tags)?;
    lacking(&desk, &recipe).await?;
    let view = desk.jobs.add_edit(&recipe, &seeds)?;
    Ok((StatusCode::CREATED, Json(view)))
}

/// `POST /api/upscales`: has a tool make a finished picture twice as large each way.
async fn add_upscale(
    State(desk): State<Desk>,
    asked: Result<Json<ToolAsked>, JsonRejection>,
) -> Result<(StatusCode, Json<EditView>), Failure> {
    add_work(&desk, Operation::Upscale, asked).await
}

/// `POST /api/cutouts`: has a tool take the background out of a finished picture.
async fn add_cutout(
    State(desk): State<Desk>,
    asked: Result<Json<ToolAsked>, JsonRejection>,
) -> Result<(StatusCode, Json<EditView>), Failure> {
    add_work(&desk, Operation::Cutout, asked).await
}

/// Has a tool that does `operation` make one finished picture of a finished picture, as an edit
/// of it is made. Refused while ComfyUI tells that it lacks the tool's files or nodes; when it
/// cannot tell, the picture waits for it.
async fn add_work(
    desk: &Desk,
    operation: Operation,
    asked: Result<Json<ToolAsked>, JsonRejection>,
) -> Result<(StatusCode, Json<EditView>), Failure> {
    let Json(asked) = asked.map_err(|rejection| unreadable(&rejection))?;
    let size = desk.jobs.size(asked.picture).map_err(as_picture)?;
    let installed = tools_installed(desk).await;
    let has = |path: &str| {
        installed
            .as_ref()
            .map_or(true, |installed| installed.has(path))
    };
    let recipe = orders::work(&desk.catalog, operation, &asked, size, has).map_err(bad)?;
    tool_ready(desk, &recipe, &installed).await?;
    let view = desk.jobs.add_edit(&recipe, &[0])?;
    Ok((StatusCode::CREATED, Json(view)))
}

/// `refused`, of the size of a picture asked for as an input, told of the picture asked for.
pub(crate) fn as_picture(refused: Refused) -> Refused {
    match refused {
        Refused::NotFound(why) => Refused::NotFound(why.replacen("inputs:", "picture:", 1)),
        Refused::Conflict(why) => Refused::Conflict(why.replacen("inputs:", "picture:", 1)),
        failed @ Refused::Failed(_) => failed,
    }
}

/// Which of the files of the tools of the catalogs `ComfyUI` has, or why it could not tell.
pub(crate) async fn tools_installed(desk: &Desk) -> Result<crate::comfyui::Installed, String> {
    let paths: Vec<&str> = desk
        .catalog
        .tools
        .iter()
        .flat_map(|tool| tool.files.iter().map(|used| used.path.as_str()))
        .collect();
    desk.comfyui.installed(paths).await
}

/// Refuses the work of a tool of `recipe` while `ComfyUI` tells that it lacks its nodes (409)
/// or, by `installed`, its files (400); when it cannot tell, the picture waits for it.
pub(crate) async fn tool_ready(
    desk: &Desk,
    recipe: &Recipe,
    installed: &Result<crate::comfyui::Installed, String>,
) -> Result<(), Failure> {
    let Some(tool) = desk.catalog.tool(&recipe.model) else {
        return Ok(());
    };
    let nodes = crate::comfyui::tool_nodes(tool.kind);
    if let Ok(false) = desk.comfyui.has_nodes(nodes).await {
        return Err(Failure(
            StatusCode::CONFLICT,
            format!(
                "ComfyUI lacks the nodes `{}` is run with ({}): install {}",
                tool.id,
                nodes.join(", "),
                crate::comfyui::tool_package(tool.kind)
            ),
        ));
    }
    if let Ok(installed) = installed {
        let missing = tool.missing(|path| installed.has(path));
        if !missing.is_empty() {
            return Err(bad(format!(
                "tool: ComfyUI does not have {}",
                missing.join(", ")
            )));
        }
    }
    Ok(())
}

async fn edit_view(State(desk): State<Desk>, Id(id): Id) -> Result<Json<EditView>, Failure> {
    Ok(Json(desk.jobs.edit(id)?))
}

/// The largest picture the user may bring, in bytes.
pub(crate) const IMPORT_MOST: usize = 64 << 20;
/// The largest `ControlNet` guidance image upload, in bytes (32 MiB).
const CONTROL_IMAGE_MOST: usize = 32 << 20;

/// Refuses a body that `headers` do not tell to be a picture (`Content-Type: image/…`), which
/// no form of another page can send.
pub(crate) fn told_a_picture(headers: &axum::http::HeaderMap) -> Result<(), Failure> {
    let picture = headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|kind| kind.to_str().ok())
        .is_some_and(|kind| kind.trim_start().to_ascii_lowercase().starts_with("image/"));
    if picture {
        Ok(())
    } else {
        Err(Failure(
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            "the body is to be told a picture: Content-Type image/png, image/jpeg or image/webp"
                .to_owned(),
        ))
    }
}
/// The longest mask of an inpaint, in characters of its data URL: a mask of the largest
/// picture painted in strokes is a small part of it.
const MASK_MOST: usize = 16 << 20;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Brought {
    /// The name of its file.
    name: Option<String>,
}

/// The longest name of a picture brought that is kept, in characters.
const NAME_MOST: usize = 200;

/// `POST /api/imports?name=`: keeps the picture of the body (PNG, JPEG or WebP) on the shelf.
/// The body is told to be a picture (`Content-Type: image/…`), which no form of another page
/// can send.
async fn import(
    State(desk): State<Desk>,
    Asking(brought): Asking<Brought>,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> Result<(StatusCode, Json<FinalView>), Failure> {
    told_a_picture(&headers)?;
    let kept = crate::picture::imported(&body).map_err(bad)?;
    let name: String = brought
        .name
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("picture")
        .chars()
        .take(NAME_MOST)
        .collect();
    let view = desk.jobs.import(&name, &kept)?;
    Ok((StatusCode::CREATED, Json(view)))
}

/// `POST /api/control-images`: uploads a `ControlNet` guidance image (PNG/JPEG/WebP, up to 32 MiB),
/// normalizes to PNG without generating a WebP thumbnail, deduplicates by SHA-256, and stores it
/// apart from the shelf.
async fn add_control_image(
    State(desk): State<Desk>,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> Result<(StatusCode, Json<crate::store::ControlImage>), Failure> {
    told_a_picture(&headers)?;
    let kept = crate::picture::normalized(&body).map_err(bad)?;
    let image = desk.jobs.add_control_image(&kept)?;
    Ok((StatusCode::CREATED, Json(image)))
}

/// `DELETE /api/control-images/{id}`: deletes an unreferenced `ControlNet` guidance image.
async fn delete_control_image(State(desk): State<Desk>, Id(id): Id) -> Result<StatusCode, Failure> {
    desk.jobs.delete_control_image(id)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/control-images/{id}`: serves the stored PNG of a `ControlNet` guidance image.
async fn control_image(State(desk): State<Desk>, Id(id): Id) -> Result<Response, Failure> {
    let png = desk.jobs.control_image(id)?;
    Ok((
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        png,
    )
        .into_response())
}

/// `GET /api/gachas?before=&limit=`: the gachas, the last asked for first.
async fn gachas(
    State(desk): State<Desk>,
    Asking(page): Asking<Page>,
) -> Result<Json<serde_json::Value>, Failure> {
    let gachas = desk.jobs.gachas(page.before, page.limit())?;
    Ok(Json(json!({ "gachas": gachas })))
}

async fn gacha(State(desk): State<Desk>, Id(id): Id) -> Result<Json<GachaView>, Failure> {
    Ok(Json(desk.jobs.gacha(id)?))
}

/// `POST /api/gachas/{id}/cancel`: cancels the candidates still to be drawn.
async fn cancel_gacha(State(desk): State<Desk>, Id(id): Id) -> Result<Json<GachaView>, Failure> {
    desk.jobs.cancel(Kind::Draft, id)?;
    Ok(Json(desk.jobs.gacha(id)?))
}

async fn delete_gacha(State(desk): State<Desk>, Id(id): Id) -> Result<StatusCode, Failure> {
    desk.jobs.delete(Kind::Draft, id)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn candidate_picture(State(desk): State<Desk>, Id(id): Id) -> Result<Response, Failure> {
    let bytes = desk.jobs.picture(Kind::Draft, id, Size::Small)?;
    Ok(picture("image/webp", None, bytes))
}

/// A picture of a job: what it is, and the name it is saved by. The picture of a job never
/// changes once it is drawn.
pub(crate) fn picture(
    content_type: &'static str,
    name: Option<String>,
    bytes: Vec<u8>,
) -> Response {
    let mut response = (
        [
            (header::CONTENT_TYPE, content_type),
            (
                header::CACHE_CONTROL,
                "private, max-age=31536000, immutable",
            ),
        ],
        bytes,
    )
        .into_response();
    if let Some(name) = name
        && let Ok(value) = format!("inline; filename=\"{name}\"").parse()
    {
        response
            .headers_mut()
            .insert(header::CONTENT_DISPOSITION, value);
    }
    response
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FinalAsked {
    /// The candidate whose finished picture is asked for.
    candidate: i64,
}

/// `POST /api/finals`: asks for the finished picture of a drawn candidate: 201 when it is asked
/// for now, 200 with the one asked for before while that is to be drawn or drawn.
async fn add_final(
    State(desk): State<Desk>,
    asked: Result<Json<FinalAsked>, JsonRejection>,
) -> Result<(StatusCode, Json<FinalView>), Failure> {
    let Json(asked) = asked.map_err(|rejection| unreadable(&rejection))?;
    let (view, added) = desk.jobs.add_final(asked.candidate)?;
    let status = if added {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    Ok((status, Json(view)))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShelfPage {
    before: Option<i64>,
    limit: Option<u32>,
    /// What made them: `gacha`, `edit` or `import`.
    kind: Option<Made>,
}

/// `GET /api/finals?before=&limit=&kind=`: the finished pictures of the shelf, the last first,
/// of one kind when it is told.
async fn finals(
    State(desk): State<Desk>,
    Asking(page): Asking<ShelfPage>,
) -> Result<Json<serde_json::Value>, Failure> {
    let limit = Page {
        before: page.before,
        limit: page.limit,
    }
    .limit();
    let finals = desk.jobs.finals(page.before, limit, page.kind)?;
    Ok(Json(json!({ "finals": finals })))
}

async fn final_view(State(desk): State<Desk>, Id(id): Id) -> Result<Json<FinalView>, Failure> {
    Ok(Json(desk.jobs.final_view(id)?))
}

async fn cancel_final(State(desk): State<Desk>, Id(id): Id) -> Result<Json<FinalView>, Failure> {
    desk.jobs.cancel(Kind::Final, id)?;
    Ok(Json(desk.jobs.final_view(id)?))
}

async fn delete_final(State(desk): State<Desk>, Id(id): Id) -> Result<StatusCode, Failure> {
    desk.jobs.delete(Kind::Final, id)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `GET /api/finals/{id}/small`: the finished picture as a small WebP, as a draft is.
async fn final_small(State(desk): State<Desk>, Id(id): Id) -> Result<Response, Failure> {
    let bytes = desk.jobs.picture(Kind::Final, id, Size::Small)?;
    Ok(picture("image/webp", None, bytes))
}

async fn final_picture(State(desk): State<Desk>, Id(id): Id) -> Result<Response, Failure> {
    let bytes = desk.jobs.picture(Kind::Final, id, Size::Whole)?;
    Ok(picture(
        "image/png",
        Some(format!("image-desk-{id}.png")),
        bytes,
    ))
}

/// How many entries of the history a search answers when it is not told, and at most.
const HISTORY: u32 = 30;
const HISTORY_MAX: u32 = 200;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Searched {
    #[serde(default)]
    q: String,
    /// `gacha` or `edit` alone.
    kind: Option<Made>,
    offset: Option<u32>,
    limit: Option<u32>,
}

/// `GET /api/history?q=&kind=&offset=&limit=`: the prompts gachas and edits were asked for,
/// each once with what it was used with last, that hold every word of `q`, the last used first.
async fn history(
    State(desk): State<Desk>,
    Asking(searched): Asking<Searched>,
) -> Result<Json<serde_json::Value>, Failure> {
    let limit = searched.limit.unwrap_or(HISTORY).clamp(1, HISTORY_MAX);
    let entries = desk.jobs.history(
        &searched.q,
        searched.kind,
        searched.offset.unwrap_or(0),
        limit,
    )?;
    Ok(Json(json!({ "history": entries })))
}

/// `DELETE /api/history/{id}`: removes an entry of the history.
async fn delete_history(State(desk): State<Desk>, Id(id): Id) -> Result<StatusCode, Failure> {
    desk.jobs.delete_history(id)?;
    Ok(StatusCode::NO_CONTENT)
}

const fn default_apply_pose_tags() -> bool {
    true
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    /// The id of a model of the catalogs.
    model: String,
    positive: String,
    #[serde(default)]
    negative: String,
    #[serde(default)]
    pose_id: Option<i64>,
    #[serde(default = "default_apply_pose_tags")]
    apply_pose_tags: bool,
}

/// A prompt as it is read and as the model is sent it.
#[derive(Debug, Serialize)]
struct Read {
    items: Vec<Item>,
    sent: String,
    /// Items are weighted, and the model reads no weights: they are left out.
    weights_left_out: bool,
}

/// `POST /api/prompts/preview`: how the prompts are read, item by item, and what a model is
/// sent: `{"model", "positive", "negative"?, "pose_id"?, "apply_pose_tags"?}`.
async fn preview(
    State(desk): State<Desk>,
    written: Result<Json<Written>, JsonRejection>,
) -> Result<Json<serde_json::Value>, Failure> {
    let Json(written) = written.map_err(|rejection| unreadable(&rejection))?;
    let model = desk.catalog.model(&written.model).ok_or_else(|| {
        bad(format!(
            "model: there is no model `{}` in the catalogs",
            written.model
        ))
    })?;
    let family = model.family;
    prompt::checked("positive", &written.positive).map_err(bad)?;
    prompt::checked("negative", &written.negative).map_err(bad)?;
    let effective_positive = match resolve_pose_tags(
        &desk,
        Some(family),
        written.pose_id,
        written.apply_pose_tags,
    )? {
        Some(pose_tags) => prompt::merge_tags(&written.positive, &pose_tags),
        None => written.positive.clone(),
    };
    let weights = prompt::syntax(family).weights;
    let read = |text: &str| -> Result<Read, Failure> {
        let (items, rendered) = rendered(&desk, text, family)?;
        Ok(Read {
            sent: rendered.text,
            weights_left_out: !weights && items.iter().any(|item| (item.weight - 1.0).abs() > 1e-9),
            items,
        })
    };
    Ok(Json(json!({
        "model": model.id,
        "family": family,
        "weights": weights,
        "positive": read(&effective_positive)?,
        "negative": read(&written.negative)?,
    })))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Converting {
    text: String,
    to: crate::convert::To,
}

/// `POST /api/prompts/convert`: converts a prompt of tags into words, or of words into tags, by
/// the LLM of the settings, one at a time. What is given is not changed.
async fn convert(
    State(desk): State<Desk>,
    asked: Result<Json<Converting>, JsonRejection>,
) -> Result<Json<crate::convert::Converted>, Failure> {
    use crate::convert::Failed;
    let Json(asked) = asked.map_err(|rejection| unreadable(&rejection))?;
    let converter = desk.converter.as_ref().ok_or_else(|| {
        Failure(
            StatusCode::CONFLICT,
            "no LLM is set: give the settings an llm with its url".to_owned(),
        )
    })?;
    match converter.convert(&asked.text, asked.to).await {
        Ok(done) => Ok(Json(done)),
        Err(Failed::Busy) => Err(Failure(
            StatusCode::CONFLICT,
            "another prompt is being converted: ask again once it is".to_owned(),
        )),
        Err(Failed::Empty) => Err(bad("text: it holds nothing to convert")),
        Err(Failed::Llm(why)) => {
            tracing::warn!(%why, "a prompt was not converted");
            Err(Failure(StatusCode::BAD_GATEWAY, why))
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct After {
    /// The revision the page saw last: the answer waits for another.
    after: Option<u64>,
}

/// `GET /api/queue?after=`: where the queue stands. With the revision the page saw last, the
/// answer waits until something changes, or a while.
async fn queue(
    State(desk): State<Desk>,
    Asking(after): Asking<After>,
) -> Result<Json<Status>, Failure> {
    let status = desk.jobs.status()?;
    if after.after != Some(status.revision) {
        return Ok(Json(status));
    }
    desk.jobs.changed_from(status.revision, LONG_POLL).await;
    Ok(Json(desk.jobs.status()?))
}

/// The answer to a hold that was not put, or not lifted.
fn unheld(unheld: Unheld) -> Failure {
    match unheld {
        Unheld::Refused(refusal) => bad(refusal.why()),
        Unheld::Storage(why) => Failure(StatusCode::INTERNAL_SERVER_ERROR, why),
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Waiting {
    wait: Option<String>,
}

/// `GET /api/hold?wait=`: where the queue stands; with `wait`, once nothing is drawn or after
/// so many seconds (600 at most).
async fn standing(
    State(desk): State<Desk>,
    Asking(waiting): Asking<Waiting>,
) -> Result<Json<hold::Standing>, Failure> {
    let seconds = match waiting.wait.as_deref().map(str::parse::<u64>) {
        None => 0,
        Some(Ok(seconds)) => seconds,
        Some(Err(_)) => return Err(bad("wait: a whole number of seconds".to_owned())),
    };
    Ok(Json(desk.jobs.standing_after(hold::wait(seconds)).await?))
}

/// What the queue is held with.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct NewHold {
    by: String,
    reason: String,
    #[serde(default)]
    minutes: hold::Minutes,
}

/// `PUT /api/hold`: holds the queue for `by`, for `reason`, for `minutes` (30 when left out,
/// `null` until it is lifted), in the place of a hold of the same name.
async fn hold_queue(
    State(desk): State<Desk>,
    asked: Result<Json<NewHold>, JsonRejection>,
) -> Result<Json<hold::Standing>, Failure> {
    let Json(new) = asked.map_err(|rejection| unreadable(&rejection))?;
    desk.jobs
        .hold(&new.by, &new.reason, &new.minutes)
        .map(Json)
        .map_err(unheld)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Lifting {
    by: Option<String>,
}

/// `DELETE /api/hold?by=`: lifts the hold of `by`, or every hold without it.
async fn resume_queue(
    State(desk): State<Desk>,
    Asking(lifting): Asking<Lifting>,
) -> Result<Json<hold::Standing>, Failure> {
    desk.jobs
        .resume(lifting.by.as_deref())
        .map(Json)
        .map_err(unheld)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_serde_refuses_is_told_as_the_api_tells_why_by_the_field() {
        for (whole, told) in [
            (
                "Failed to deserialize query string: missing field `note`",
                "note: it is missing",
            ),
            (
                "Failed to deserialize query string: unknown field `notes`, expected one of `sender`, `note`, `source`, `name`",
                "notes: there is no such field (the fields are sender, note, source, name)",
            ),
            (
                "Failed to deserialize the JSON body into the target type: count: invalid type: string \"two\", expected u32 at line 1 column 14",
                "count: invalid type: string \"two\", expected u32",
            ),
            (
                "Failed to deserialize the JSON body into the target type: missing field `prompt` at line 1 column 20",
                "prompt: it is missing",
            ),
            (
                "Failed to deserialize query string: from: unknown field `from`, expected `name`",
                "from: there is no such field (the fields are name)",
            ),
            (
                "Failed to deserialize query string: limit: invalid digit found in string",
                "limit: invalid digit found in string",
            ),
            (
                "Failed to deserialize query string: duplicate field `limit`",
                "limit: it is given twice",
            ),
            (
                "Failed to deserialize query string: invalid digit found in string",
                "the request: invalid digit found in string",
            ),
            (
                "Failed to parse the request body as JSON: EOF while parsing an object at line 1 column 1",
                "the request: EOF while parsing an object",
            ),
        ] {
            assert_eq!(plain(whole), told, "{whole}");
        }
    }
}
