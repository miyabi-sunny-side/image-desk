//! HTTP routes for 3D character models: CRUD, mesh generation + auto-rigging (`/generate`,
//! `/rig`), external `.glb`/`.fbx`/`.vrm` upload (`/import`), and binary/preview serving.
use axum::{
    Json, Router,
    body::Bytes,
    extract::{DefaultBodyLimit, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use image_desk_catalog::ToolKind;
use serde::Deserialize;
use serde_json::json;
use std::path::Path;

use crate::Desk;
use crate::api::{Asking, Failure, Id, bad, unreadable};
use crate::models3d::{self, IMPORT_MAX, Model3d, NewGenerated, UpdateModel3d};

pub fn routes() -> Router<Desk> {
    Router::new()
        .route("/models-3d", get(list_models))
        .route("/models-3d/generate", post(generate_model))
        .route(
            "/models-3d/import",
            post(import_model).layer(DefaultBodyLimit::max(IMPORT_MAX)),
        )
        .route(
            "/models-3d/{id}",
            get(get_model).patch(update_model).delete(delete_model),
        )
        .route("/models-3d/{id}/rig", post(rig_model))
        .route("/models-3d/{id}/file", get(get_file))
        .route("/models-3d/{id}/preview", get(get_preview))
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ListQuery {
    #[serde(default)]
    character_id: Option<i64>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileQuery {
    #[serde(default)]
    raw: Option<u8>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportQuery {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    reading: Option<String>,
    #[serde(default)]
    filename: Option<String>,
    #[serde(default)]
    character_id: Option<i64>,
}

fn default_rig_none() -> String {
    "none".to_owned()
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GenerateAsked {
    name: String,
    #[serde(default)]
    reading: String,
    #[serde(default)]
    character_id: Option<i64>,
    #[serde(default)]
    picture: Option<i64>,
    #[serde(default)]
    turnaround_id: Option<i64>,
    mesh_backend: String,
    #[serde(default = "default_rig_none")]
    rig_backend: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RigAsked {
    rig_backend: String,
}

fn mesh_tool_kind(backend: &str) -> Result<ToolKind, Failure> {
    match backend {
        "trellis2" => Ok(ToolKind::Trellis2),
        "hunyuan3d" => Ok(ToolKind::Hunyuan3d),
        _ => Err(bad("mesh_backend: must be `trellis2` or `hunyuan3d`")),
    }
}

fn optional_rig_tool_kind(backend: &str) -> Result<Option<ToolKind>, Failure> {
    match backend {
        "none" => Ok(None),
        "unirig" => Ok(Some(ToolKind::UniRig)),
        "make-it-animatable" => Ok(Some(ToolKind::MakeItAnimatable)),
        _ => Err(bad(
            "rig_backend: must be `none`, `unirig`, or `make-it-animatable`",
        )),
    }
}

fn rig_tool_kind(backend: &str) -> Result<ToolKind, Failure> {
    match backend {
        "unirig" => Ok(ToolKind::UniRig),
        "make-it-animatable" => Ok(ToolKind::MakeItAnimatable),
        _ => Err(bad("rig_backend: must be `unirig` or `make-it-animatable`")),
    }
}

async fn list_models(
    State(desk): State<Desk>,
    Asking(query): Asking<ListQuery>,
) -> Result<Json<serde_json::Value>, Failure> {
    let models = desk.jobs.list_models_3d(query.character_id)?;
    Ok(Json(json!({ "models": models })))
}

async fn get_model(State(desk): State<Desk>, Id(id): Id) -> Result<Json<Model3d>, Failure> {
    let model = desk
        .jobs
        .model_3d(id)?
        .ok_or_else(|| Failure(StatusCode::NOT_FOUND, format!("there is no 3D model {id}")))?;
    Ok(Json(model))
}

async fn generate_model(
    State(desk): State<Desk>,
    asked: Result<Json<GenerateAsked>, JsonRejection>,
) -> Result<(StatusCode, Json<Model3d>), Failure> {
    let Json(input) = asked.map_err(|rejection| unreadable(&rejection))?;
    let trimmed = input.name.trim();
    if trimmed.is_empty() || trimmed.chars().count() > models3d::NAME_MAX {
        return Err(bad(format!(
            "name: must be 1 to {} characters",
            models3d::NAME_MAX
        )));
    }
    if input.picture.is_none() && input.turnaround_id.is_none() {
        return Err(bad("either `picture` or `turnaround_id` is required"));
    }
    let mesh_kind = mesh_tool_kind(&input.mesh_backend)?;
    let rig_kind = optional_rig_tool_kind(&input.rig_backend)?;
    crate::turnaround_routes::require_tool(&desk, mesh_kind).await?;
    if let Some(rig_kind) = rig_kind {
        crate::turnaround_routes::require_tool(&desk, rig_kind).await?;
    }

    let item = desk.jobs.create_generated_model_3d(&NewGenerated {
        name: trimmed,
        reading: &input.reading,
        character_id: input.character_id,
        source_picture: input.picture,
        source_turnaround: input.turnaround_id,
        mesh_backend: &input.mesh_backend,
        rig_backend: &input.rig_backend,
    })?;
    Ok((StatusCode::ACCEPTED, Json(item)))
}

fn stem_of(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
        .trim()
        .to_owned()
}

async fn import_model(
    State(desk): State<Desk>,
    Asking(query): Asking<ImportQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(StatusCode, Json<Model3d>), Failure> {
    let ct = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    let filename = query
        .filename
        .clone()
        .unwrap_or_else(|| "model.glb".to_owned());
    let name = query
        .name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| stem_of(&filename));
    if name.trim().is_empty() || name.chars().count() > models3d::NAME_MAX {
        return Err(bad(format!(
            "name: must be 1 to {} characters",
            models3d::NAME_MAX
        )));
    }
    if ct.starts_with("text/") {
        return Err(bad("expected binary 3D model file (.glb, .fbx, .vrm)"));
    }
    let (format, rigged) = models3d::validate_import(&filename, &body).map_err(bad)?;
    let reading = query.reading.unwrap_or_default();
    let item =
        desk.jobs
            .import_model_3d(&name, &reading, query.character_id, format, rigged, &body)?;
    Ok((StatusCode::CREATED, Json(item)))
}

async fn update_model(
    State(desk): State<Desk>,
    Id(id): Id,
    asked: Result<Json<UpdateModel3d>, JsonRejection>,
) -> Result<Json<Model3d>, Failure> {
    let Json(patch) = asked.map_err(|rejection| unreadable(&rejection))?;
    if let Some(name) = &patch.name {
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed.chars().count() > models3d::NAME_MAX {
            return Err(bad(format!(
                "name: must be 1 to {} characters",
                models3d::NAME_MAX
            )));
        }
    }
    let item = desk.jobs.update_model_3d(id, &patch)?;
    Ok(Json(item))
}

async fn delete_model(State(desk): State<Desk>, Id(id): Id) -> Result<StatusCode, Failure> {
    desk.jobs.delete_model_3d(id)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn rig_model(
    State(desk): State<Desk>,
    Id(id): Id,
    asked: Result<Json<RigAsked>, JsonRejection>,
) -> Result<(StatusCode, Json<Model3d>), Failure> {
    let Json(input) = asked.map_err(|rejection| unreadable(&rejection))?;
    let rig_kind = rig_tool_kind(&input.rig_backend)?;
    if desk.jobs.model_3d(id)?.is_none() {
        return Err(Failure(
            StatusCode::NOT_FOUND,
            format!("there is no 3D model {id}"),
        ));
    }
    crate::turnaround_routes::require_tool(&desk, rig_kind).await?;
    let item = desk.jobs.queue_model_3d_rig(id, &input.rig_backend)?;
    Ok((StatusCode::ACCEPTED, Json(item)))
}

async fn get_file(
    State(desk): State<Desk>,
    Id(id): Id,
    Asking(query): Asking<FileQuery>,
) -> Result<impl IntoResponse, Failure> {
    let raw = query.raw.unwrap_or(0) != 0;
    let (filename, mime, bytes) = desk.jobs.model_3d_file(id, raw)?;
    let disposition = format!("inline; filename=\"{filename}\"");
    Ok((
        [
            (header::CONTENT_TYPE, mime.to_owned()),
            (header::CONTENT_DISPOSITION, disposition),
        ],
        bytes,
    ))
}

async fn get_preview(State(desk): State<Desk>, Id(id): Id) -> Result<impl IntoResponse, Failure> {
    let bytes = desk.jobs.model_3d_preview(id)?;
    Ok(([(header::CONTENT_TYPE, "image/webp")], bytes))
}
