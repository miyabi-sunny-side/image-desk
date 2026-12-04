//! The routes of the album and its labels, under `/api`. Errors are told as `{"error": "..."}`,
//! as the other routes do.
use axum::{
    Json, Router,
    extract::{FromRequestParts, Path, State, rejection::JsonRejection},
    http::{StatusCode, request::Parts},
    routing::{get, put},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Desk;
use crate::album::{self, Label, Page};
use crate::api::{Asking, Failure, Id, bad, unreadable};
use crate::jobs::now;
use crate::store::{FinalView, Made, Refused};

/// How many pictures of the album a page holds when it is not told, and at most.
const PAGE: u32 = 50;
const PAGE_MAX: u32 = 200;

pub fn routes() -> Router<Desk> {
    Router::new()
        .route("/album", get(list))
        .route("/album/{picture}", get(entry).put(add).delete(remove))
        .route(
            "/album/{picture}/labels/{label}",
            put(put_label).delete(take_label),
        )
        .route("/labels", get(labels).post(create_label))
        .route("/labels/{id}", put(rename_label).delete(delete_label))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Asked {
    /// The ids of the labels every picture is to bear, separated by commas.
    labels: Option<String>,
    kind: Option<Made>,
    offset: Option<u32>,
    limit: Option<u32>,
}

/// The ids of labels `text` names, separated by commas.
fn label_ids(text: Option<&str>) -> Result<Vec<i64>, Failure> {
    text.unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(|id| {
            id.parse::<i64>()
                .map_err(|_| bad(format!("labels: `{id}` is no id of a label")))
        })
        .collect()
}

/// `GET /api/album?labels=&kind=&offset=&limit=`: the pictures of the album, the last put in
/// first, of every label of `labels` and of one `kind`, a page at a time.
async fn list(
    State(desk): State<Desk>,
    Asking(asked): Asking<Asked>,
) -> Result<Json<Page>, Failure> {
    let labels = label_ids(asked.labels.as_deref())?;
    let limit = asked.limit.unwrap_or(PAGE).clamp(1, PAGE_MAX);
    let page = desk
        .jobs
        .with_db(|conn| album::page(conn, &labels, asked.kind, asked.offset.unwrap_or(0), limit))?;
    Ok(Json(page))
}

/// A picture and a label of the path.
struct Both(i64, i64);

impl<S: Send + Sync> FromRequestParts<S> for Both {
    type Rejection = Failure;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Failure> {
        Path::<(i64, i64)>::from_request_parts(parts, state)
            .await
            .map(|Path((picture, label))| Self(picture, label))
            .map_err(|rejection| bad(rejection.body_text()))
    }
}

/// Picture `picture` as the album tells it.
fn told(desk: &Desk, picture: i64) -> Result<FinalView, Failure> {
    desk.jobs
        .with_db(|conn| album::get(conn, picture))?
        .ok_or_else(|| Refused::NotFound(format!("picture {picture} is not in the album")).into())
}

async fn entry(State(desk): State<Desk>, Id(picture): Id) -> Result<Json<FinalView>, Failure> {
    told(&desk, picture).map(Json)
}

/// `PUT /api/album/{picture}`: puts a finished picture in the album.
async fn add(State(desk): State<Desk>, Id(picture): Id) -> Result<Json<FinalView>, Failure> {
    desk.jobs
        .changing(|conn| album::add(conn, picture, now()))?;
    told(&desk, picture).map(Json)
}

/// `DELETE /api/album/{picture}`: takes a picture out of the album, with its labels.
async fn remove(State(desk): State<Desk>, Id(picture): Id) -> Result<StatusCode, Failure> {
    desk.jobs.changing(|conn| album::remove(conn, picture))?;
    Ok(StatusCode::NO_CONTENT)
}

/// `PUT /api/album/{picture}/labels/{label}`: puts a label on a picture, and the picture in the
/// album.
async fn put_label(
    State(desk): State<Desk>,
    Both(picture, label): Both,
) -> Result<Json<FinalView>, Failure> {
    desk.jobs
        .changing(|conn| album::put_label(conn, picture, label, now()))?;
    told(&desk, picture).map(Json)
}

/// `DELETE /api/album/{picture}/labels/{label}`: takes a label off a picture, which stays in the
/// album.
async fn take_label(
    State(desk): State<Desk>,
    Both(picture, label): Both,
) -> Result<Json<FinalView>, Failure> {
    desk.jobs
        .changing(|conn| album::take_label(conn, picture, label))?;
    told(&desk, picture).map(Json)
}

/// `GET /api/labels`: the labels by their names, each with how many pictures bear it, and how
/// many pictures the album holds.
async fn labels(State(desk): State<Desk>) -> Result<Json<Value>, Failure> {
    let (labels, size) = desk
        .jobs
        .with_db(|conn| Ok((album::labels(conn)?, album::size(conn)?)))?;
    Ok(Json(json!({ "labels": labels, "album": size })))
}

/// Keeps `given` as label `id`, a new one when there is none.
fn keep(
    desk: &Desk,
    id: Option<i64>,
    given: Result<Json<album::Given>, JsonRejection>,
) -> Result<Json<Label>, Failure> {
    let Json(given) = given.map_err(|rejection| unreadable(&rejection))?;
    let named = album::named(&given).map_err(bad)?;
    let kept = desk
        .jobs
        .changing(|conn| album::keep(conn, id, &named, now()))?;
    Ok(Json(kept))
}

/// `POST /api/labels`: keeps a label.
async fn create_label(
    State(desk): State<Desk>,
    given: Result<Json<album::Given>, JsonRejection>,
) -> Result<(StatusCode, Json<Label>), Failure> {
    keep(&desk, None, given).map(|kept| (StatusCode::CREATED, kept))
}

/// `PUT /api/labels/{id}`: renames a label.
async fn rename_label(
    State(desk): State<Desk>,
    Id(id): Id,
    given: Result<Json<album::Given>, JsonRejection>,
) -> Result<Json<Label>, Failure> {
    keep(&desk, Some(id), given)
}

/// `DELETE /api/labels/{id}`: lets a label go; its pictures stay in the album.
async fn delete_label(State(desk): State<Desk>, Id(id): Id) -> Result<StatusCode, Failure> {
    desk.jobs.changing(|conn| album::delete_label(conn, id))?;
    Ok(StatusCode::NO_CONTENT)
}
