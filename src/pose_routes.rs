//! HTTP routes for 3D poses: CRUD (`/api/poses`, `/api/poses/{id}`) and external PNG/ZIP import
//! (`/api/poses/import`).
use axum::{
    Json, Router,
    body::Bytes,
    extract::{
        DefaultBodyLimit, FromRequest as _, Multipart, Request, State, rejection::JsonRejection,
    },
    http::{StatusCode, header},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;
use std::path::Path;

use crate::Desk;
use crate::api::{Asking, Failure, Id, bad, unreadable};
use crate::poses::{self, CreatePose, MapSlot, Pose, UpdatePose};

/// Maximum body size for `POST /api/poses/import` (64 MiB).
const IMPORT_MAX: usize = 64 << 20;

pub fn routes() -> Router<Desk> {
    Router::new()
        .route("/poses", get(list_poses).post(create_pose))
        .route(
            "/poses/import",
            post(import_pose).layer(DefaultBodyLimit::max(IMPORT_MAX)),
        )
        .route("/poses/extract", post(extract_pose))
        .route("/poses/extract/{id}", get(get_pose_extraction))
        .route(
            "/poses/{id}",
            get(get_pose).patch(update_pose).delete(delete_pose),
        )
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ListQuery {
    #[serde(default)]
    q: String,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct ImportQuery {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    filename: Option<String>,
    #[serde(default)]
    tags: Option<String>,
}

async fn list_poses(
    State(desk): State<Desk>,
    Asking(query): Asking<ListQuery>,
) -> Result<Json<serde_json::Value>, Failure> {
    let poses = desk.jobs.list_poses(&query.q)?;
    Ok(Json(json!({ "poses": poses })))
}

async fn get_pose(State(desk): State<Desk>, Id(id): Id) -> Result<Json<Pose>, Failure> {
    let pose = desk
        .jobs
        .pose(id)?
        .ok_or_else(|| Failure(StatusCode::NOT_FOUND, format!("there is no pose {id}")))?;
    Ok(Json(pose))
}

fn validate_create(input: &CreatePose) -> Result<(), Failure> {
    let name = input.name.trim();
    if name.is_empty() || name.chars().count() > poses::NAME_MAX {
        return Err(bad(format!(
            "name: must be 1 to {} characters",
            poses::NAME_MAX
        )));
    }
    crate::prompt::checked("tags", &input.tags).map_err(bad)?;
    if let Some(doc) = &input.pose_json {
        poses::validate_pose_json(doc).map_err(bad)?;
    }
    Ok(())
}

async fn create_pose(
    State(desk): State<Desk>,
    asked: Result<Json<CreatePose>, JsonRejection>,
) -> Result<(StatusCode, Json<Pose>), Failure> {
    let Json(input) = asked.map_err(|rejection| unreadable(&rejection))?;
    validate_create(&input)?;
    let pose = desk.jobs.create_pose(&input)?;
    Ok((StatusCode::CREATED, Json(pose)))
}

async fn update_pose(
    State(desk): State<Desk>,
    Id(id): Id,
    asked: Result<Json<UpdatePose>, JsonRejection>,
) -> Result<Json<Pose>, Failure> {
    let Json(patch) = asked.map_err(|rejection| unreadable(&rejection))?;
    if let Some(name) = &patch.name {
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed.chars().count() > poses::NAME_MAX {
            return Err(bad(format!(
                "name: must be 1 to {} characters",
                poses::NAME_MAX
            )));
        }
    }
    if let Some(tags) = &patch.tags {
        crate::prompt::checked("tags", tags).map_err(bad)?;
    }
    if let Some(Some(doc)) = &patch.pose_json {
        poses::validate_pose_json(doc).map_err(bad)?;
    }
    let pose = desk.jobs.update_pose(id, &patch)?;
    Ok(Json(pose))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExtractAsked {
    picture: i64,
    #[serde(default)]
    name: Option<String>,
}

async fn extract_pose(
    State(desk): State<Desk>,
    asked: Result<Json<ExtractAsked>, JsonRejection>,
) -> Result<(StatusCode, Json<poses::PoseExtraction>), Failure> {
    let Json(input) = asked.map_err(|rejection| unreadable(&rejection))?;
    if let Some(name) = &input.name {
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed.chars().count() > poses::NAME_MAX {
            return Err(bad(format!(
                "name: must be 1 to {} characters",
                poses::NAME_MAX
            )));
        }
    }
    crate::turnaround_routes::require_tool(&desk, image_desk_catalog::ToolKind::Sam3dBody).await?;
    let raw_name = input
        .name
        .unwrap_or_else(|| format!("SAM 3D Pose #{}", input.picture));
    let job = desk.jobs.create_pose_extraction(input.picture, &raw_name)?;
    Ok((StatusCode::ACCEPTED, Json(job)))
}

async fn get_pose_extraction(
    State(desk): State<Desk>,
    Id(id): Id,
) -> Result<Json<poses::PoseExtraction>, Failure> {
    let job = desk.jobs.pose_extraction(id)?.ok_or_else(|| {
        Failure(
            StatusCode::NOT_FOUND,
            format!("there is no pose extraction {id}"),
        )
    })?;
    Ok(Json(job))
}

async fn delete_pose(State(desk): State<Desk>, Id(id): Id) -> Result<StatusCode, Failure> {
    desk.jobs.delete_pose(id)?;
    Ok(StatusCode::NO_CONTENT)
}

fn stem_of(name: &str) -> String {
    Path::new(name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(name)
        .trim()
        .to_owned()
}

/// `POST /api/poses/import`: imports external PNG/JPEG/WebP files or a ZIP archive into
/// `control_images` and creates a `poses` record with automatic slot classification.
async fn import_pose(
    State(desk): State<Desk>,
    Asking(query): Asking<ImportQuery>,
    request: Request,
) -> Result<(StatusCode, Json<Pose>), Failure> {
    let ct_lower = request
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .trim_start()
        .to_ascii_lowercase();

    let mut name = query.name.unwrap_or_default();
    let mut tags = query.tags.unwrap_or_default();
    let mut images: Vec<(String, crate::picture::Normalized)> = Vec::new();

    if ct_lower.starts_with("multipart/form-data") {
        let mut multipart = Multipart::from_request(request, &desk)
            .await
            .map_err(|err| bad(err.body_text()))?;
        while let Some(field) = multipart
            .next_field()
            .await
            .map_err(|err| bad(err.body_text()))?
        {
            let field_name = field.name().unwrap_or("").to_owned();
            let filename = field.file_name().map(str::to_owned);
            let data = field.bytes().await.map_err(|err| bad(err.body_text()))?;
            if field_name == "name" && filename.is_none() {
                String::from_utf8_lossy(&data).trim().clone_into(&mut name);
            } else if field_name == "tags" && filename.is_none() {
                String::from_utf8_lossy(&data).trim().clone_into(&mut tags);
            } else if let Some(fname) = filename {
                if fname.to_ascii_lowercase().ends_with(".zip") || data.starts_with(b"PK\x03\x04") {
                    if name.is_empty() {
                        name = stem_of(&fname);
                    }
                    images.extend(poses::extract_zip_images(&data).map_err(bad)?);
                } else {
                    if name.is_empty() {
                        name = stem_of(&fname);
                    }
                    let kept = crate::picture::normalized(&data)
                        .map_err(|e| bad(format!("{fname}: {e}")))?;
                    images.push((fname, kept));
                }
            }
        }
    } else if ct_lower.contains("zip") || ct_lower.starts_with("image/") {
        let body = Bytes::from_request(request, &desk)
            .await
            .map_err(|err| bad(err.body_text()))?;
        if ct_lower.contains("zip") || body.starts_with(b"PK\x03\x04") {
            images = poses::extract_zip_images(&body).map_err(bad)?;
            if name.is_empty()
                && let Some(fname) = &query.filename
            {
                name = stem_of(fname);
            }
        } else {
            let fname = query.filename.unwrap_or_else(|| "pose.png".to_owned());
            if name.is_empty() {
                name = stem_of(&fname);
            }
            let kept = crate::picture::normalized(&body).map_err(bad)?;
            images.push((fname, kept));
        }
    } else {
        let body = Bytes::from_request(request, &desk)
            .await
            .map_err(|err| bad(err.body_text()))?;
        if body.starts_with(b"PK\x03\x04") {
            images = poses::extract_zip_images(&body).map_err(bad)?;
            if name.is_empty()
                && let Some(fname) = &query.filename
            {
                name = stem_of(fname);
            }
        } else {
            return Err(Failure(
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                "expected image/*, application/zip, or multipart/form-data".into(),
            ));
        }
    }

    if images.is_empty() {
        return Err(bad("import: no images provided"));
    }
    crate::prompt::checked("tags", &tags).map_err(bad)?;

    // Resolve winning image per slot before persisting to `control_images` so duplicate-slot
    // uploads never leave orphaned rows or files on disk.
    let mut openpose_kept = None;
    let mut depth_kept = None;
    let mut normal_kept = None;
    let mut preview_kept = None;

    for (fname, kept) in images {
        match poses::classify_filename(&fname) {
            MapSlot::Openpose => openpose_kept = Some(kept),
            MapSlot::Depth => depth_kept = Some(kept),
            MapSlot::Normal => normal_kept = Some(kept),
            MapSlot::Preview => {
                if preview_kept.is_none() {
                    preview_kept = Some(kept);
                }
            }
        }
    }

    let openpose_image = openpose_kept
        .map(|kept| desk.jobs.add_control_image(&kept).map(|saved| saved.id))
        .transpose()?;
    let depth_image = depth_kept
        .map(|kept| desk.jobs.add_control_image(&kept).map(|saved| saved.id))
        .transpose()?;
    let normal_image = normal_kept
        .map(|kept| desk.jobs.add_control_image(&kept).map(|saved| saved.id))
        .transpose()?;
    let mut preview_image = preview_kept
        .map(|kept| desk.jobs.add_control_image(&kept).map(|saved| saved.id))
        .transpose()?;
    if preview_image.is_none() {
        preview_image = openpose_image.or(depth_image).or(normal_image);
    }
    let unique = desk.jobs.unique_pose_name(&name)?;
    let pose = desk.jobs.create_pose(&CreatePose {
        name: unique,
        reading: String::new(),
        pose_json: None,
        tags,
        openpose_image,
        depth_image,
        normal_image,
        preview_image,
    })?;
    Ok((StatusCode::CREATED, Json(pose)))
}
