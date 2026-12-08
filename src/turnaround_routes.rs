//! HTTP routes for 360-degree turnarounds and VGGT multiview geometry estimation:
//! `/api/turnarounds`, `/api/turnarounds/{id}`, `/api/turnarounds/{id}/vggt`,
//! `/api/turnarounds/{id}/frames/{idx}`, `/api/turnarounds/{id}/vggt/cameras`.
use axum::{
    Json, Router,
    extract::{Path, State, rejection::JsonRejection},
    http::{StatusCode, header},
    response::IntoResponse,
    routing::{get, post},
};
use image_desk_catalog::ToolKind;
use serde::Deserialize;
use serde_json::json;

use crate::Desk;
use crate::api::{Failure, Id, bad, random, unreadable};
use crate::orders::SEED_MAX;
use crate::store::FinalView;
use crate::turnarounds::{FRAME_COUNT_DEFAULT, FRAME_COUNT_MAX, FRAME_COUNT_MIN, Turnaround};

pub fn routes() -> Router<Desk> {
    Router::new()
        .route(
            "/turnarounds",
            get(list_turnarounds).post(create_turnaround),
        )
        .route(
            "/turnarounds/{id}",
            get(get_turnaround).delete(delete_turnaround),
        )
        .route("/turnarounds/{id}/cancel", post(cancel_turnaround))
        .route("/turnarounds/{id}/vggt", post(run_vggt))
        .route("/turnarounds/{id}/video", get(get_video))
        .route("/turnarounds/{id}/frames/{idx}", get(get_frame))
        .route(
            "/turnarounds/{id}/frames/{idx}/save",
            post(save_frame_to_shelf),
        )
        .route("/turnarounds/{id}/vggt/cameras", get(get_cameras))
}

/// Ensures at least one catalog tool of `kind` is configured and its ComfyUI nodes + model files
/// are installed. Returns `503 Service Unavailable` with a clear explanation otherwise.
pub(crate) async fn require_tool(desk: &Desk, kind: ToolKind) -> Result<(), Failure> {
    let tools: Vec<_> = desk
        .catalog
        .tools
        .iter()
        .filter(|tool| tool.kind == kind)
        .collect();
    if tools.is_empty() {
        return Err(Failure(
            StatusCode::SERVICE_UNAVAILABLE,
            format!(
                "tool `{kind:?}` is not configured in the catalog; install the required model and nodes"
            ),
        ));
    }
    let has_nodes = desk
        .comfyui
        .has_nodes(crate::comfyui::tool_nodes(kind))
        .await
        .unwrap_or(false);
    if !has_nodes {
        return Err(Failure(
            StatusCode::SERVICE_UNAVAILABLE,
            format!(
                "ComfyUI lacks the required nodes for {} ({})",
                tools[0].name,
                crate::comfyui::tool_package(kind)
            ),
        ));
    }
    let files: Vec<&str> = tools
        .iter()
        .flat_map(|t| t.files.iter().map(|u| u.path.as_str()))
        .collect();
    let installed = desk
        .comfyui
        .installed(files)
        .await
        .map_err(|err| Failure(StatusCode::SERVICE_UNAVAILABLE, err))?;
    let ready = tools.iter().any(|t| {
        t.missing(|p| crate::comfyui::tool_has_file(&installed, true, p))
            .is_empty()
    });
    if !ready {
        let missing = tools[0].missing(|p| crate::comfyui::tool_has_file(&installed, true, p));
        return Err(Failure(
            StatusCode::SERVICE_UNAVAILABLE,
            format!(
                "{} is missing model files: {}",
                tools[0].name,
                missing.join(", ")
            ),
        ));
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateTurnaround {
    picture: i64,
    #[serde(default)]
    frame_count: Option<u32>,
    #[serde(default)]
    cutout: bool,
    #[serde(default)]
    run_vggt: bool,
    #[serde(default)]
    seed: Option<u64>,
}

async fn list_turnarounds(State(desk): State<Desk>) -> Result<Json<serde_json::Value>, Failure> {
    let turnarounds = desk.jobs.list_turnarounds()?;
    Ok(Json(json!({ "turnarounds": turnarounds })))
}

async fn get_turnaround(State(desk): State<Desk>, Id(id): Id) -> Result<Json<Turnaround>, Failure> {
    let item = desk.jobs.turnaround(id)?.ok_or_else(|| {
        Failure(
            StatusCode::NOT_FOUND,
            format!("there is no turnaround {id}"),
        )
    })?;
    Ok(Json(item))
}

async fn create_turnaround(
    State(desk): State<Desk>,
    asked: Result<Json<CreateTurnaround>, JsonRejection>,
) -> Result<(StatusCode, Json<Turnaround>), Failure> {
    let Json(input) = asked.map_err(|rejection| unreadable(&rejection))?;
    let frame_count = input.frame_count.unwrap_or(FRAME_COUNT_DEFAULT);
    if !(FRAME_COUNT_MIN..=FRAME_COUNT_MAX).contains(&frame_count) {
        return Err(bad(format!(
            "frame_count: must be between {FRAME_COUNT_MIN} and {FRAME_COUNT_MAX}"
        )));
    }
    if let Some(seed) = input.seed
        && seed > SEED_MAX
    {
        return Err(bad(format!("seed: {seed} is not at most {SEED_MAX}")));
    }
    require_tool(&desk, ToolKind::MiniminiH3Turnaround).await?;
    if input.cutout {
        require_tool(&desk, ToolKind::Ben3).await?;
    }
    if input.run_vggt {
        require_tool(&desk, ToolKind::VggtGeometry).await?;
    }
    let chosen_seed = input.seed.unwrap_or_else(|| random() % (SEED_MAX + 1));
    let item = desk.jobs.create_turnaround_with_seed(
        input.picture,
        frame_count,
        input.cutout,
        input.run_vggt,
        Some(chosen_seed),
    )?;
    Ok((StatusCode::ACCEPTED, Json(item)))
}

async fn delete_turnaround(State(desk): State<Desk>, Id(id): Id) -> Result<StatusCode, Failure> {
    desk.jobs.delete_turnaround(id)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn cancel_turnaround(
    State(desk): State<Desk>,
    Id(id): Id,
) -> Result<Json<Turnaround>, Failure> {
    let item = desk.jobs.cancel_turnaround(id)?;
    Ok(Json(item))
}

async fn run_vggt(
    State(desk): State<Desk>,
    Id(id): Id,
) -> Result<(StatusCode, Json<Turnaround>), Failure> {
    require_tool(&desk, ToolKind::VggtGeometry).await?;
    let item = desk.jobs.queue_turnaround_vggt(id)?;
    Ok((StatusCode::ACCEPTED, Json(item)))
}

async fn get_video(State(desk): State<Desk>, Id(id): Id) -> Result<impl IntoResponse, Failure> {
    let bytes = desk.jobs.turnaround_video(id)?;
    Ok(([(header::CONTENT_TYPE, "video/mp4")], bytes))
}

async fn get_frame(
    State(desk): State<Desk>,
    Path((id, idx)): Path<(i64, usize)>,
) -> Result<impl IntoResponse, Failure> {
    if id <= 0 {
        return Err(bad("id: must be positive"));
    }
    let bytes = desk.jobs.turnaround_frame(id, idx)?;
    Ok(([(header::CONTENT_TYPE, "image/png")], bytes))
}

/// `POST /api/turnarounds/{id}/frames/{idx}/save`: imports extracted turnaround frame `idx`
/// directly onto the shelf as a finished picture so the user can inspect, edit, upscale, cut out,
/// or add that angle to a character without downloading and re-uploading.
async fn save_frame_to_shelf(
    State(desk): State<Desk>,
    Path((id, idx)): Path<(i64, usize)>,
) -> Result<(StatusCode, Json<FinalView>), Failure> {
    if id <= 0 {
        return Err(bad("id: must be positive"));
    }
    let bytes = desk.jobs.turnaround_frame(id, idx)?;
    let kept = crate::picture::imported(&bytes).map_err(bad)?;
    let name = format!("turnaround-{id}-frame-{}.png", idx + 1);
    let view = desk.jobs.import(&name, &kept)?;
    Ok((StatusCode::CREATED, Json(view)))
}

async fn get_cameras(State(desk): State<Desk>, Id(id): Id) -> Result<impl IntoResponse, Failure> {
    let bytes = desk.jobs.turnaround_vggt_cameras(id)?;
    Ok(([(header::CONTENT_TYPE, "application/json")], bytes))
}
