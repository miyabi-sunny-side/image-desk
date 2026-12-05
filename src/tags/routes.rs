//! The routes of the tag dictionary, under `/api/tags`. Errors are told as `{"error": "..."}`,
//! as the other routes do.
use axum::{
    Json, Router,
    extract::{State, rejection::JsonRejection},
    http::StatusCode,
    routing::{get, post, put},
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::Status;
use super::characters;
use super::lookup::{self, Detail, Of, Refused, Values};
use super::presets::Seeded;
use super::sets::{Category, Given, Set};
use crate::Desk;
use crate::api::{Asking, Failure, Id, bad, unreadable};

/// How many candidates a search answers when it is not told, and at most.
const SUGGESTED: usize = 20;
const SUGGESTED_MAX: usize = 100;
/// How many tags a list holds when it is not told, and at most.
const LISTED: u32 = 50;
const LISTED_MAX: u32 = 500;

pub fn routes() -> Router<Desk> {
    Router::new()
        .route("/tags", get(list))
        .route("/tags/dictionary", get(status).delete(remove))
        .route("/tags/dictionary/fetch", post(fetch))
        .route("/tags/dictionary/cancel", post(cancel))
        .route("/tags/suggest", get(suggest))
        .route("/tags/categories", get(categories))
        .route("/tags/entry", get(entry))
        .route(
            "/tags/overrides",
            get(overrides).put(set_override).delete(delete_override),
        )
        .route("/sets", get(sets).post(create_set))
        .route("/sets/seed", post(seed_sets))
        .route("/sets/{id}", put(update_set).delete(delete_set))
        .route("/characters", get(characters).post(create_character))
        .route(
            "/characters/{id}",
            get(character)
                .patch(change_character)
                .delete(delete_character),
        )
}

impl From<Refused> for Failure {
    fn from(refused: Refused) -> Self {
        match refused {
            Refused::Bad(why) => Self(StatusCode::BAD_REQUEST, why),
            Refused::NotFound(why) => Self(StatusCode::NOT_FOUND, why),
            Refused::Conflict(why) => Self(StatusCode::CONFLICT, why),
            Refused::Failed(why) => {
                tracing::error!(%why, "the dictionary or the LoRAs failed");
                Self(StatusCode::INTERNAL_SERVER_ERROR, why)
            }
        }
    }
}

/// `GET /api/tags/dictionary`: the dictionary in use, the one pinned, the sources and the fetch
/// running or the last one.
async fn status(State(desk): State<Desk>) -> Result<Json<Status>, Failure> {
    Ok(Json(desk.tags.status()?))
}

/// `DELETE /api/tags/dictionary`: removes the dictionary; the user's overrides stay.
async fn remove(State(desk): State<Desk>) -> Result<StatusCode, Failure> {
    desk.tags.remove()?;
    Ok(StatusCode::NO_CONTENT)
}

/// `POST /api/tags/dictionary/fetch`: starts making the dictionary anew from its sources.
async fn fetch(State(desk): State<Desk>) -> Result<(StatusCode, Json<Status>), Failure> {
    Ok((StatusCode::ACCEPTED, Json(desk.tags.fetch()?)))
}

/// `POST /api/tags/dictionary/cancel`: stops the fetch running; the dictionary in use stays.
async fn cancel(State(desk): State<Desk>) -> Result<Json<Status>, Failure> {
    Ok(Json(desk.tags.cancel()?))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Typed {
    q: String,
    limit: Option<usize>,
    /// The model chosen: the LoRAs of its family are candidates too.
    model: Option<String>,
}

/// `GET /api/tags/suggest?q=&limit=&model=`: the candidates of what is typed, each with its
/// `kind`.
async fn suggest(
    State(desk): State<Desk>,
    Asking(typed): Asking<Typed>,
) -> Result<Json<Value>, Failure> {
    let limit = typed.limit.unwrap_or(SUGGESTED).clamp(1, SUGGESTED_MAX);
    let family = match &typed.model {
        Some(id) => Some(
            desk.catalog
                .model(id)
                .ok_or_else(|| bad(format!("model: there is no model `{id}` in the catalogs")))?
                .family,
        ),
        None => None,
    };
    let loras = match family {
        Some(family) => desk.loras.suggest(&typed.q, family)?,
        None => Vec::new(),
    };
    let found = desk.tags.suggest(&typed.q, limit, family, loras)?;
    Ok(Json(json!({ "suggestions": found })))
}

/// `GET /api/tags/categories`: the categories and their slots, with how many tags each holds.
async fn categories(State(desk): State<Desk>) -> Result<Json<Value>, Failure> {
    Ok(Json(json!({ "categories": desk.tags.categories()? })))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Listing {
    slot: Option<String>,
    category: Option<String>,
    q: Option<String>,
    offset: Option<u32>,
    limit: Option<u32>,
}

/// `GET /api/tags?slot=|category=&q=&offset=&limit=`: the tags of a slot or a category, those
/// whose name, Japanese name or reading holds what `q` reads as when it is given, the most used
/// first, and how many it holds.
async fn list(
    State(desk): State<Desk>,
    Asking(listing): Asking<Listing>,
) -> Result<Json<Value>, Failure> {
    let of = match (listing.slot, listing.category) {
        (Some(slot), None) => Of::Slot(slot),
        (None, Some(category)) => Of::Category(category),
        _ => return Err(bad("give a slot or a category")),
    };
    let limit = listing.limit.unwrap_or(LISTED).clamp(1, LISTED_MAX);
    let (tags, total) = desk.tags.list(
        &of,
        listing.q.as_deref().unwrap_or(""),
        listing.offset.unwrap_or(0),
        limit,
    )?;
    // each with what a prompt is written with, as a search gives it
    let tags: Vec<Value> = tags
        .into_iter()
        .map(|tag| {
            let insert = lookup::written(&tag.name);
            let mut listed = json!(tag);
            listed["insert"] = json!(insert);
            listed
        })
        .collect();
    Ok(Json(json!({ "tags": tags, "total": total })))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Named {
    name: String,
}

/// `GET /api/tags/entry?name=`: one tag with all that is known of it.
async fn entry(
    State(desk): State<Desk>,
    Asking(named): Asking<Named>,
) -> Result<Json<Detail>, Failure> {
    Ok(Json(desk.tags.entry(&named.name)?))
}

/// `GET /api/tags/overrides`: the tags the user has overrides of, the last changed first.
async fn overrides(State(desk): State<Desk>) -> Result<Json<Value>, Failure> {
    Ok(Json(json!({ "overrides": desk.tags.overrides()? })))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Own {
    name: String,
    ja: Option<String>,
    reading: Option<String>,
    slot: Option<String>,
}

/// `PUT /api/tags/overrides`: keeps the user's Japanese name, reading and slot of a tag, each
/// where it is given, over what was kept before. A tag the dictionary does not have becomes the
/// user's own.
async fn set_override(
    State(desk): State<Desk>,
    own: Result<Json<Own>, JsonRejection>,
) -> Result<Json<Detail>, Failure> {
    let Json(own) = own.map_err(|rejection| unreadable(&rejection))?;
    let values = Values {
        ja: own.ja,
        reading: own.reading,
        slot: own.slot,
    };
    Ok(Json(desk.tags.set_override(&own.name, &values)?))
}

/// `DELETE /api/tags/overrides?name=`: lets go of the user's own for a tag.
async fn delete_override(
    State(desk): State<Desk>,
    Asking(named): Asking<Named>,
) -> Result<StatusCode, Failure> {
    desk.tags.delete_override(&named.name)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SetGiven {
    label: String,
    #[serde(default)]
    reading: Option<String>,
    body: String,
    #[serde(default)]
    category: Category,
}

impl From<SetGiven> for Given {
    fn from(given: SetGiven) -> Self {
        Self {
            label: given.label,
            reading: given.reading,
            body: given.body,
            category: given.category,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SetsQuery {
    category: Option<String>,
}

/// `GET /api/sets`: the prompt sets, optionally filtered by `category`, the last changed first.
async fn sets(
    State(desk): State<Desk>,
    Asking(query): Asking<SetsQuery>,
) -> Result<Json<Value>, Failure> {
    let category = query.category.as_deref().map(Category::parse).transpose()?;
    Ok(Json(json!({ "sets": desk.tags.sets(category)? })))
}

/// `POST /api/sets/seed`: imports the built-in presets, skipping any already present.
async fn seed_sets(State(desk): State<Desk>) -> Result<Json<Seeded>, Failure> {
    Ok(Json(desk.tags.seed_sets()?))
}

/// `POST /api/sets`: keeps a prompt set, `{"label", "reading"?, "body"}`.
async fn create_set(
    State(desk): State<Desk>,
    given: Result<Json<SetGiven>, JsonRejection>,
) -> Result<(StatusCode, Json<Set>), Failure> {
    let Json(given) = given.map_err(|rejection| unreadable(&rejection))?;
    Ok((
        StatusCode::CREATED,
        Json(desk.tags.create_set(&given.into())?),
    ))
}

/// `PUT /api/sets/{id}`: changes a prompt set.
async fn update_set(
    State(desk): State<Desk>,
    Id(id): Id,
    given: Result<Json<SetGiven>, JsonRejection>,
) -> Result<Json<Set>, Failure> {
    let Json(given) = given.map_err(|rejection| unreadable(&rejection))?;
    Ok(Json(desk.tags.update_set(id, &given.into())?))
}

/// `DELETE /api/sets/{id}`: removes a prompt set.
async fn delete_set(State(desk): State<Desk>, Id(id): Id) -> Result<StatusCode, Failure> {
    desk.tags.delete_set(id)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CharacterGiven {
    name: String,
    reading: Option<String>,
    #[serde(default)]
    memo: String,
    #[serde(default)]
    tags: String,
    #[serde(default)]
    description: String,
    voice_id: Option<String>,
    #[serde(default)]
    pictures: Vec<characters::Picked>,
}

/// `GET /api/characters`: the characters, the last changed first, each with its pictures.
async fn characters(State(desk): State<Desk>) -> Result<Json<Value>, Failure> {
    Ok(Json(json!({ "characters": desk.tags.characters()? })))
}

/// `POST /api/characters`: keeps a character: its name, prompts, voice and pictures.
async fn create_character(
    State(desk): State<Desk>,
    given: Result<Json<CharacterGiven>, JsonRejection>,
) -> Result<(StatusCode, Json<characters::Character>), Failure> {
    let Json(given) = given.map_err(|rejection| unreadable(&rejection))?;
    let given = characters::Given {
        name: given.name,
        reading: given.reading,
        memo: given.memo,
        tags: given.tags,
        description: given.description,
        voice_id: given.voice_id,
        pictures: given.pictures,
    };
    Ok((
        StatusCode::CREATED,
        Json(desk.tags.create_character(&given)?),
    ))
}

/// `GET /api/characters/{id}`: a character, its prompts and its pictures, with where each is
/// fetched whole and small.
async fn character(
    State(desk): State<Desk>,
    Id(id): Id,
) -> Result<Json<characters::Character>, Failure> {
    Ok(Json(desk.tags.character(id)?))
}

/// `PATCH /api/characters/{id}`: changes what is given of a character; pictures given take the
/// place of all it held.
async fn change_character(
    State(desk): State<Desk>,
    Id(id): Id,
    changes: Result<Json<characters::Changes>, JsonRejection>,
) -> Result<Json<characters::Character>, Failure> {
    let Json(changes) = changes.map_err(|rejection| unreadable(&rejection))?;
    Ok(Json(desk.tags.change_character(id, changes)?))
}

/// `DELETE /api/characters/{id}`: removes a character; its pictures stay on the shelf.
async fn delete_character(State(desk): State<Desk>, Id(id): Id) -> Result<StatusCode, Failure> {
    desk.tags.delete_character(id)?;
    Ok(StatusCode::NO_CONTENT)
}
