//! The routes of the templates of edits, the flows and their runs, under `/api`. Errors are
//! told as `{"error": "..."}`, as the other routes do.
use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Desk;
use crate::api::{
    Asking, Failure, Id, as_picture, bad, lacking, random, tool_ready, tools_installed, unreadable,
    writer,
};
use crate::flows::{self, Flow, Planned, Run};
use crate::jobs::now;
use crate::orders::{self, EditAsked, Recipe, SEED_MAX, ToolAsked};
use crate::store::{EditView, Refused};
use crate::templates::{self, Template};

pub fn routes() -> Router<Desk> {
    Router::new()
        .route("/templates", get(list_templates).post(create_template))
        .route(
            "/templates/{id}",
            get(template).put(update_template).delete(delete_template),
        )
        .route("/templates/{id}/apply", post(apply))
        .route("/flows", get(list_flows).post(create_flow))
        .route(
            "/flows/{id}",
            get(flow).put(update_flow).delete(delete_flow),
        )
        .route("/flows/{id}/runs", post(run_flow))
        .route("/runs", get(list_runs))
        .route("/runs/{id}", get(run).delete(forget_run))
        .route("/runs/{id}/cancel", post(cancel_run))
}

async fn list_templates(State(desk): State<Desk>) -> Result<Json<Value>, Failure> {
    let templates = desk.jobs.with_db(|conn| templates::list(conn))?;
    Ok(Json(json!({ "templates": templates })))
}

fn found(desk: &Desk, id: i64) -> Result<Template, Failure> {
    desk.jobs
        .with_db(|conn| templates::get(conn, id))?
        .ok_or_else(|| Refused::NotFound(format!("there is no template {id}")).into())
}

async fn template(State(desk): State<Desk>, Id(id): Id) -> Result<Json<Template>, Failure> {
    found(&desk, id).map(Json)
}

/// Keeps `given` as template `id`, a new one when there is none.
fn keep_template(
    desk: &Desk,
    id: Option<i64>,
    given: Result<Json<templates::Given>, JsonRejection>,
) -> Result<Json<Template>, Failure> {
    let Json(given) = given.map_err(|rejection| unreadable(&rejection))?;
    let checked = templates::checked(&desk.catalog, &given).map_err(bad)?;
    let kept = desk
        .jobs
        .with_db(|conn| templates::keep(conn, id, &checked, now()))?;
    Ok(Json(kept))
}

/// `POST /api/templates`: keeps a template.
async fn create_template(
    State(desk): State<Desk>,
    given: Result<Json<templates::Given>, JsonRejection>,
) -> Result<(StatusCode, Json<Template>), Failure> {
    keep_template(&desk, None, given).map(|kept| (StatusCode::CREATED, kept))
}

/// `PUT /api/templates/{id}`: changes a template, as `POST` keeps one.
async fn update_template(
    State(desk): State<Desk>,
    Id(id): Id,
    given: Result<Json<templates::Given>, JsonRejection>,
) -> Result<Json<Template>, Failure> {
    keep_template(&desk, Some(id), given)
}

async fn delete_template(State(desk): State<Desk>, Id(id): Id) -> Result<StatusCode, Failure> {
    desk.jobs.with_db(|conn| templates::delete(conn, id))?;
    Ok(StatusCode::NO_CONTENT)
}

/// What a template is applied to.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Applying {
    /// The finished picture of the shelf it edits, its first picture.
    picture: i64,
    /// The seed of its first picture; the desk chooses one when it is not told.
    #[serde(default)]
    seed: Option<u64>,
}

/// The recipe and the seeds of `template` applied to picture `picture` (0 for the picture a
/// step before makes) of `size`, from `seed`: of one picture alone when `one`, as a step of a
/// flow makes. `has` tells which files of the tools `ComfyUI` has.
fn applied(
    desk: &Desk,
    template: &Template,
    picture: i64,
    size: (u32, u32),
    seed: Option<u64>,
    one: bool,
    has: &dyn Fn(&str) -> bool,
) -> Result<(Recipe, Vec<u64>), Failure> {
    let failed = |why: String| {
        bad(format!(
            "template {} ({}): {why}",
            template.id, template.name
        ))
    };
    if let Some(model) = &template.model {
        let asked = EditAsked {
            model: model.clone(),
            inputs: std::iter::once(picture)
                .chain(template.references.iter().copied())
                .collect(),
            prompt: template.prompt.clone(),
            width: None,
            height: None,
            count: if one { 1 } else { template.count },
            seed,
            magic_prompt: template.edit_options.magic_prompt,
            snapback: template.edit_options.snapback,
        };
        return orders::edit(&desk.catalog, asked, random(), &writer(desk), Some(size))
            .map_err(failed);
    }
    let operation = template
        .tool
        .ok_or_else(|| failed("it is of no model and no tool".to_owned()))?;
    let asked = ToolAsked {
        picture,
        tool: template.tool_id.clone(),
        ..ToolAsked::default()
    };
    orders::work(&desk.catalog, operation, &asked, size, has)
        .map(|recipe| (recipe, vec![0]))
        .map_err(failed)
}

/// Refuses `recipe` while `ComfyUI` tells that it lacks what it is made with.
async fn ready(
    desk: &Desk,
    recipe: &Recipe,
    installed: &Result<crate::comfyui::Installed, String>,
) -> Result<(), Failure> {
    if recipe.tool.is_some() {
        tool_ready(desk, recipe, installed).await
    } else {
        lacking(desk, recipe).await
    }
}

/// `POST /api/templates/{id}/apply`: has template `id` edit a picture of the shelf, as an edit
/// of it is asked for.
async fn apply(
    State(desk): State<Desk>,
    Id(id): Id,
    asked: Result<Json<Applying>, JsonRejection>,
) -> Result<(StatusCode, Json<EditView>), Failure> {
    let Json(asked) = asked.map_err(|rejection| unreadable(&rejection))?;
    let template = found(&desk, id)?;
    let size = desk.jobs.size(asked.picture).map_err(as_picture)?;
    let installed = tools_installed(&desk).await;
    let has = |path: &str| {
        installed
            .as_ref()
            .map_or(true, |installed| installed.has(path))
    };
    let (recipe, seeds) = applied(
        &desk,
        &template,
        asked.picture,
        size,
        asked.seed,
        false,
        &has,
    )?;
    ready(&desk, &recipe, &installed).await?;
    let view = desk.jobs.add_edit(&recipe, &seeds)?;
    Ok((StatusCode::CREATED, Json(view)))
}

async fn list_flows(State(desk): State<Desk>) -> Result<Json<Value>, Failure> {
    let flows = desk.jobs.with_db(|conn| flows::list(conn))?;
    Ok(Json(json!({ "flows": flows })))
}

fn found_flow(desk: &Desk, id: i64) -> Result<Flow, Failure> {
    desk.jobs
        .with_db(|conn| flows::get(conn, id))?
        .ok_or_else(|| Refused::NotFound(format!("there is no flow {id}")).into())
}

async fn flow(State(desk): State<Desk>, Id(id): Id) -> Result<Json<Flow>, Failure> {
    found_flow(&desk, id).map(Json)
}

/// Keeps `given` as flow `id`, a new one when there is none.
fn keep_flow(
    desk: &Desk,
    id: Option<i64>,
    given: Result<Json<flows::Given>, JsonRejection>,
) -> Result<Json<Flow>, Failure> {
    let Json(given) = given.map_err(|rejection| unreadable(&rejection))?;
    let (named, steps) = flows::checked(&given).map_err(bad)?;
    let kept = desk
        .jobs
        .with_db(|conn| flows::keep(conn, id, &named, &steps, now()))?;
    Ok(Json(kept))
}

/// `POST /api/flows`: keeps a flow of templates.
async fn create_flow(
    State(desk): State<Desk>,
    given: Result<Json<flows::Given>, JsonRejection>,
) -> Result<(StatusCode, Json<Flow>), Failure> {
    keep_flow(&desk, None, given).map(|kept| (StatusCode::CREATED, kept))
}

/// `PUT /api/flows/{id}`: changes a flow, as `POST` keeps one.
async fn update_flow(
    State(desk): State<Desk>,
    Id(id): Id,
    given: Result<Json<flows::Given>, JsonRejection>,
) -> Result<Json<Flow>, Failure> {
    keep_flow(&desk, Some(id), given)
}

async fn delete_flow(State(desk): State<Desk>, Id(id): Id) -> Result<StatusCode, Failure> {
    desk.jobs.with_db(|conn| flows::delete(conn, id))?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/flows/{id}/runs`: runs flow `id` from a picture of the shelf. Every step is
/// written down and checked before the first is asked for: each makes one picture, the first
/// step's seed being `seed` (or one the desk chooses) and each next step's the one after.
async fn run_flow(
    State(desk): State<Desk>,
    Id(id): Id,
    asked: Result<Json<Applying>, JsonRejection>,
) -> Result<(StatusCode, Json<Run>), Failure> {
    let Json(asked) = asked.map_err(|rejection| unreadable(&rejection))?;
    let flow = found_flow(&desk, id)?;
    let mut size = desk.jobs.size(asked.picture).map_err(as_picture)?;
    let installed = tools_installed(&desk).await;
    let has = |path: &str| {
        installed
            .as_ref()
            .map_or(true, |installed| installed.has(path))
    };
    let steps = u64::try_from(flow.steps.len()).unwrap_or(u64::MAX);
    let first = match asked.seed {
        Some(seed) if seed <= SEED_MAX - steps => seed,
        Some(seed) => {
            return Err(bad(format!(
                "seed: {seed} and those of the steps after it are not all at most {SEED_MAX}"
            )));
        }
        None => random() % (SEED_MAX - steps),
    };
    let mut planned = Vec::with_capacity(flow.steps.len());
    for (at, step) in flow.steps.iter().enumerate() {
        let template = found(&desk, step.template)?;
        // a reference is to be drawn before the run begins, not when its step does
        for reference in &template.references {
            desk.jobs.size(*reference)?;
        }
        let picture = if at == 0 { asked.picture } else { 0 };
        let seed = first + u64::try_from(at).unwrap_or(0);
        let (recipe, seeds) = applied(&desk, &template, picture, size, Some(seed), true, &has)?;
        ready(&desk, &recipe, &installed).await?;
        size = (recipe.settings.width, recipe.settings.height);
        planned.push(Planned {
            template: template.id,
            name: template.name,
            recipe,
            seeds,
        });
    }
    let run = desk.jobs.changing(|conn| {
        let id = flows::start(
            conn,
            Some(flow.id),
            &flow.name,
            asked.picture,
            &planned,
            now(),
        )?;
        flows::run_view(conn, id)?.ok_or_else(|| Refused::Failed(format!("run {id} is gone")))
    })?;
    Ok((StatusCode::CREATED, Json(run)))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RunsPage {
    before: Option<i64>,
    limit: Option<u32>,
}

/// `GET /api/runs?before=&limit=`: the runs of the flows, the last first (20 when not told,
/// 100 at most).
async fn list_runs(
    State(desk): State<Desk>,
    Asking(page): Asking<RunsPage>,
) -> Result<Json<Value>, Failure> {
    let limit = page.limit.unwrap_or(20).clamp(1, 100);
    let runs = desk
        .jobs
        .with_db(|conn| flows::runs(conn, page.before, limit))?;
    Ok(Json(json!({ "runs": runs })))
}

async fn run(State(desk): State<Desk>, Id(id): Id) -> Result<Json<Run>, Failure> {
    desk.jobs
        .with_db(|conn| flows::run_view(conn, id))?
        .map(Json)
        .ok_or_else(|| Refused::NotFound(format!("there is no run {id}")).into())
}

/// `DELETE /api/runs/{id}`: lets the record of a run that ended go; the pictures it made stay
/// on the shelf. A run still going is cancelled first.
async fn forget_run(State(desk): State<Desk>, Id(id): Id) -> Result<StatusCode, Failure> {
    desk.jobs.changing(|conn| flows::forget(conn, id))?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/runs/{id}/cancel`: stops run `id` at the step it is at, cancelling its pictures
/// still to be drawn. A run that ended stays as it is.
async fn cancel_run(State(desk): State<Desk>, Id(id): Id) -> Result<Json<Run>, Failure> {
    let run = desk.jobs.changing(|conn| {
        flows::cancel(conn, id, now())?;
        flows::run_view(conn, id)?.ok_or_else(|| Refused::Failed(format!("run {id} is gone")))
    })?;
    Ok(Json(run))
}
