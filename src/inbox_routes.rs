//! The routes of the inbox, under `/api`: another tool hands a picture in, the user takes it or
//! throws it away. Errors are told as `{"error": "..."}`, as the other routes do.
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State, rejection::JsonRejection},
    http::{HeaderMap, StatusCode},
    response::Response,
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::Desk;
use crate::api::{Asking, Failure, IMPORT_MOST, Id, bad, picture, told_a_picture, unreadable};
use crate::inbox::{self, Item};
use crate::jobs::Size;
use crate::store::FinalView;

pub fn routes() -> Router<Desk> {
    Router::new()
        .route(
            "/inbox",
            get(list)
                .post(hand_in)
                .layer(DefaultBodyLimit::max(IMPORT_MOST)),
        )
        .route("/inbox/{id}", get(item).delete(throw_away))
        .route("/inbox/{id}/picture", get(whole))
        .route("/inbox/{id}/small", get(small))
        .route("/inbox/{id}/take", post(take))
}

/// `POST /api/inbox?sender=&note=&source=&name=`: keeps the picture of the body (PNG, JPEG or
/// WebP, told as `Content-Type: image/…`) in the inbox, with who sends it, what they ask, where
/// it came from and the name of its file.
async fn hand_in(
    State(desk): State<Desk>,
    Asking(given): Asking<inbox::Given>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Result<(StatusCode, Json<Item>), Failure> {
    told_a_picture(&headers)?;
    let given = inbox::checked(&given).map_err(bad)?;
    let kept = crate::picture::imported(&body).map_err(bad)?;
    let item = desk.jobs.receive(&given, &kept)?;
    Ok((StatusCode::CREATED, Json(item)))
}

/// `GET /api/inbox`: the pictures of the inbox, in the order they came, and how many.
async fn list(State(desk): State<Desk>) -> Result<Json<Value>, Failure> {
    let items = desk.jobs.with_db(|conn| inbox::list(conn))?;
    Ok(Json(json!({ "count": items.len(), "items": items })))
}

async fn item(State(desk): State<Desk>, Id(id): Id) -> Result<Json<Item>, Failure> {
    desk.jobs
        .with_db(|conn| inbox::get(conn, id))?
        .map(Json)
        .ok_or_else(|| {
            crate::store::Refused::NotFound(format!("there is no picture {id} in the inbox")).into()
        })
}

async fn whole(State(desk): State<Desk>, Id(id): Id) -> Result<Response, Failure> {
    let bytes = desk.jobs.inbox_picture(id, Size::Whole)?;
    Ok(picture("image/png", Some(format!("inbox-{id}.png")), bytes))
}

async fn small(State(desk): State<Desk>, Id(id): Id) -> Result<Response, Failure> {
    let bytes = desk.jobs.inbox_picture(id, Size::Small)?;
    Ok(picture("image/webp", None, bytes))
}

/// How a picture of the inbox is taken onto the shelf.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Taking {
    /// Into the album as well.
    #[serde(default)]
    album: bool,
    /// The labels put on it, which put it in the album.
    #[serde(default)]
    labels: Vec<i64>,
}

/// `POST /api/inbox/{id}/take`: takes a picture of the inbox onto the shelf, as a picture
/// brought, and into the album when asked; it leaves the inbox.
async fn take(
    State(desk): State<Desk>,
    Id(id): Id,
    asked: Result<Json<Taking>, JsonRejection>,
) -> Result<(StatusCode, Json<FinalView>), Failure> {
    let Json(asked) = asked.map_err(|rejection| unreadable(&rejection))?;
    let view = desk.jobs.take_in(id, asked.album, &asked.labels)?;
    Ok((StatusCode::CREATED, Json(view)))
}

/// `DELETE /api/inbox/{id}`: throws a picture of the inbox away.
async fn throw_away(State(desk): State<Desk>, Id(id): Id) -> Result<StatusCode, Failure> {
    desk.jobs.throw_away(id)?;
    Ok(StatusCode::NO_CONTENT)
}
