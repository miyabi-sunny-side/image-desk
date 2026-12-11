//! The gachas, the finished pictures and the jobs that draw them, as the database keeps them.
//! A gacha is an order with a draft job for each of its seeds; a finished picture is a job of
//! the order of the candidate it was asked from, so that it is drawn as that was. An edit is
//! an order with a finished picture for each of its seeds, made from pictures of the shelf; a
//! picture the user brought is a finished picture of no order. An order lasts as long as a job
//! of it does.
use image_desk_catalog::{Gacha, Operation, Settings};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::orders::{ControlNetSlot, Holds, Prompts, Recipe};
use crate::queue::{Kind, Open, State};

/// Why the store did not do what it was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// What it was asked about is not there.
    NotFound(String),
    /// What it was asked cannot be done in the state things are in.
    Conflict(String),
    /// The database failed.
    Failed(String),
}

impl From<rusqlite::Error> for Refused {
    fn from(error: rusqlite::Error) -> Self {
        Self::Failed(error.to_string())
    }
}

type Result<T> = std::result::Result<T, Refused>;

/// A candidate of a gacha.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Candidate {
    pub id: i64,
    pub seed: u64,
    pub state: State,
    /// Why it failed, when it did.
    pub error: Option<String>,
    /// When it was first given to `ComfyUI`, and when it ended: Unix time in milliseconds.
    pub started: Option<i64>,
    pub finished: Option<i64>,
    /// The finished picture last asked for from it, if one is there.
    #[serde(rename = "final")]
    pub finished_picture: Option<Mark>,
}

/// A job, by its id, and where it stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Mark {
    pub id: i64,
    pub state: State,
}

/// A gacha and its candidates, in the order of their seeds.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GachaView {
    pub id: i64,
    /// When it was asked for: Unix time in milliseconds.
    pub created: i64,
    pub recipe: Recipe,
    pub candidates: Vec<Candidate>,
}

/// What made a finished picture of the shelf.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Made {
    /// A candidate of a gacha, finished.
    Gacha,
    /// An edit model, from pictures of the shelf or from words alone.
    Edit,
    /// The user, who brought it.
    Import,
}

/// A finished picture: of a gacha, made by an edit, or brought.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FinalView {
    pub id: i64,
    pub kind: Made,
    /// The gacha and the candidate it was asked from, while they are there.
    pub gacha: Option<i64>,
    pub candidate: Option<i64>,
    pub seed: u64,
    pub state: State,
    pub error: Option<String>,
    pub created: i64,
    pub started: Option<i64>,
    pub finished: Option<i64>,
    /// Its size, in pixels.
    pub width: u32,
    pub height: u32,
    /// The name of the file it was brought as.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// What it is drawn from: none for a picture brought.
    pub recipe: Option<Recipe>,
    /// Whether it is in the album, since when (Unix time in milliseconds) when it is, and the
    /// labels on it, by their names.
    pub album: bool,
    pub added: Option<i64>,
    pub labels: Vec<crate::album::Tag>,
    /// Where it is fetched whole, and small.
    pub picture: String,
    pub small: String,
}

/// An edit and the finished pictures it makes, in the order of their seeds.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EditView {
    pub id: i64,
    pub created: i64,
    pub recipe: Recipe,
    pub finals: Vec<FinalView>,
}

/// A job as the worker draws it.
#[derive(Debug, Clone, PartialEq)]
pub struct Job {
    pub id: i64,
    /// The order it draws.
    pub order: i64,
    pub kind: Kind,
    pub state: State,
    pub seed: u64,
    pub recipe: Recipe,
}

/// The word the database keeps `value` by: a kind, a state or a family.
fn word(value: impl Serialize) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(word)) => word,
        _ => unreachable!("kinds, states and families are words"),
    }
}

/// The value the word in `column` of `row` names.
fn named<T: DeserializeOwned>(row: &Row, column: &str) -> rusqlite::Result<T> {
    let text: String = row.get(column)?;
    serde_json::from_value(serde_json::Value::String(text)).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
    })
}

fn seed(row: &Row, column: &str) -> rusqlite::Result<u64> {
    row.get::<_, i64>(column).map(i64::cast_unsigned)
}

/// The number of this database among others.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn instance(conn: &Connection) -> Result<u64> {
    let instance: i64 = conn.query_row("SELECT instance FROM desk", [], |row| row.get(0))?;
    Ok(instance.cast_unsigned())
}

/// A stored `ControlNet` guidance image, kept apart from the shelf.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ControlImage {
    pub id: i64,
    pub width: u32,
    pub height: u32,
    pub url: String,
}

/// Inserts or reuses a control image by SHA-256. Returns `(image, created)`.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn add_control_image(
    conn: &Connection,
    sha256: &str,
    size: (u32, u32),
    now: i64,
) -> Result<(ControlImage, bool)> {
    let existing = conn
        .query_row(
            "SELECT id, width, height FROM control_images WHERE sha256 = ?1",
            [sha256],
            |row| {
                let id: i64 = row.get(0)?;
                Ok(ControlImage {
                    id,
                    width: row.get(1)?,
                    height: row.get(2)?,
                    url: format!("/api/control-images/{id}"),
                })
            },
        )
        .optional()?;
    if let Some(image) = existing {
        return Ok((image, false));
    }
    conn.execute(
        "INSERT INTO control_images (sha256, width, height, created) VALUES (?1, ?2, ?3, ?4)",
        params![sha256, size.0, size.1, now],
    )?;
    let id = conn.last_insert_rowid();
    Ok((
        ControlImage {
            id,
            width: size.0,
            height: size.1,
            url: format!("/api/control-images/{id}"),
        },
        true,
    ))
}

/// Control image `id`, if it exists.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn control_image(conn: &Connection, id: i64) -> Result<Option<ControlImage>> {
    Ok(conn
        .query_row(
            "SELECT id, width, height FROM control_images WHERE id = ?1",
            [id],
            |row| {
                let id: i64 = row.get(0)?;
                Ok(ControlImage {
                    id,
                    width: row.get(1)?,
                    height: row.get(2)?,
                    url: format!("/api/control-images/{id}"),
                })
            },
        )
        .optional()?)
}

/// Whether an open job still references control image `image_id`.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn control_image_needed(conn: &Connection, image_id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM order_controlnets c JOIN jobs j ON j.order_id = c.order_id \
         WHERE c.image_id = ?1 AND j.state IN ('waiting', 'running'))",
        [image_id],
        |row| row.get(0),
    )?)
}

/// Whether any order or saved pose references control image `image_id`.
fn control_image_referenced(conn: &Connection, image_id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM order_controlnets WHERE image_id = ?1) \
         OR EXISTS (SELECT 1 FROM poses WHERE openpose_image = ?1 OR depth_image = ?1 \
         OR normal_image = ?1 OR preview_image = ?1)",
        [image_id],
        |row| row.get(0),
    )?)
}

/// Deletes an unreferenced control image `id` from the database.
///
/// # Errors
///
/// [`Refused::NotFound`] when it does not exist, [`Refused::Conflict`] when an order or pose
/// still references it, or [`Refused::Failed`] when the database fails.
pub fn delete_control_image(conn: &Connection, id: i64) -> Result<()> {
    if control_image(conn, id)?.is_none() {
        return Err(Refused::NotFound(format!("there is no control image {id}")));
    }
    if control_image_referenced(conn, id)? {
        return Err(Refused::Conflict(format!(
            "control image {id} is still referenced by an order or pose"
        )));
    }
    conn.execute("DELETE FROM control_images WHERE id = ?1", [id])?;
    Ok(())
}

/// Deletes `control_images` rows that are referenced by neither `order_controlnets` nor `poses`.
///
/// When `candidates` is `Some`, only those IDs are considered (protecting freshly uploaded images
/// sitting in an open form). When `older_than` is `Some`, only rows with `created < older_than`
/// are pruned. Returns the IDs deleted so the caller can unlink their PNG files.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn prune_control_images(
    conn: &Connection,
    candidates: Option<&[i64]>,
    older_than: Option<i64>,
) -> Result<Vec<i64>> {
    let mut pruned = Vec::new();
    if let Some(ids) = candidates {
        let mut seen = std::collections::HashSet::with_capacity(ids.len());
        let mut del = conn.prepare(
            "DELETE FROM control_images \
             WHERE id = ?1 \
             AND (?2 IS NULL OR created < ?2) \
             AND NOT EXISTS (SELECT 1 FROM order_controlnets WHERE image_id = control_images.id) \
             AND NOT EXISTS (SELECT 1 FROM poses WHERE openpose_image = control_images.id \
                 OR depth_image = control_images.id OR normal_image = control_images.id \
                 OR preview_image = control_images.id)",
        )?;
        for &id in ids {
            if seen.insert(id) && del.execute(params![id, older_than])? > 0 {
                pruned.push(id);
            }
        }
    } else {
        let mut find = conn.prepare(
            "SELECT id FROM control_images \
             WHERE (?1 IS NULL OR created < ?1) \
             AND NOT EXISTS (SELECT 1 FROM order_controlnets WHERE image_id = control_images.id) \
             AND NOT EXISTS (SELECT 1 FROM poses WHERE openpose_image = control_images.id \
                 OR depth_image = control_images.id OR normal_image = control_images.id \
                 OR preview_image = control_images.id)",
        )?;
        let ids: Vec<i64> = find
            .query_map([older_than], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let mut del = conn.prepare("DELETE FROM control_images WHERE id = ?1")?;
        for id in ids {
            if del.execute([id])? > 0 {
                pruned.push(id);
            }
        }
    }
    Ok(pruned)
}

/// Inserts `ControlNet` slots for `order`, verifying each `image_id` exists in `control_images`.
fn insert_controlnets(tx: &Connection, order: i64, slots: &[ControlNetSlot]) -> Result<()> {
    if slots.is_empty() {
        return Ok(());
    }
    let mut add = tx.prepare(
        "INSERT INTO order_controlnets \
         (order_id, position, controlnet, mode, image_id, strength, start_percent, end_percent) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?;
    for (position, slot) in slots.iter().enumerate() {
        let exists: bool = tx.query_row(
            "SELECT EXISTS (SELECT 1 FROM control_images WHERE id = ?1)",
            [slot.image_id],
            |row| row.get(0),
        )?;
        if !exists {
            return Err(Refused::NotFound(format!(
                "controlnets[{position}].image_id: there is no control image {}",
                slot.image_id
            )));
        }
        let position = i64::try_from(position).unwrap_or(i64::MAX);
        add.execute(params![
            order,
            position,
            slot.controlnet,
            word(slot.mode),
            slot.image_id,
            slot.strength,
            slot.start_percent,
            slot.end_percent,
        ])?;
    }
    Ok(())
}

/// The columns of an order, as [`recipe`] reads them.
const RECIPE: &str = "o.model, o.family, o.positive, o.negative, \
                      coalesce(o.positive_sent, o.positive) AS positive_sent, \
                      coalesce(o.negative_sent, o.negative) AS negative_sent, o.loras, \
                      o.width, o.height, o.steps, o.cfg, o.sampler, o.scheduler, o.cut, \
                      o.kind AS order_kind, o.strength, o.tool, o.tool_options, o.edit_options, \
                      EXISTS (SELECT 1 FROM order_masks WHERE order_id = o.id) AS masked, \
                      (SELECT json_group_array(picture) FROM (SELECT picture FROM order_inputs \
                       WHERE order_id = o.id ORDER BY position)) AS inputs, \
                      (SELECT json_group_array(json_object(\
                       'controlnet', controlnet, 'mode', mode, 'image_id', image_id, \
                       'strength', strength, 'start_percent', start_percent, \
                       'end_percent', end_percent)) \
                       FROM (SELECT controlnet, mode, image_id, strength, start_percent, \
                       end_percent FROM order_controlnets WHERE order_id = o.id ORDER BY position)) \
                       AS controlnets";

/// What the JSON in `column` of `row` holds.
fn json<T: DeserializeOwned>(row: &Row, column: &str) -> rusqlite::Result<T> {
    let text: String = row.get(column)?;
    serde_json::from_str(&text).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
    })
}

fn recipe(row: &Row) -> rusqlite::Result<Recipe> {
    let tool: Option<Operation> = match row.get::<_, Option<String>>("tool")? {
        Some(_) => Some(named(row, "tool")?),
        None => None,
    };
    Ok(Recipe {
        model: row.get("model")?,
        // the work of a tool has none
        family: match tool {
            Some(_) => None,
            None => Some(named(row, "family")?),
        },
        positive: row.get("positive")?,
        negative: row.get("negative")?,
        sent: Prompts {
            positive: row.get("positive_sent")?,
            negative: row.get("negative_sent")?,
        },
        loras: match row.get::<_, Option<String>>("loras")? {
            Some(_) => json(row, "loras")?,
            None => Vec::new(),
        },
        settings: Settings {
            width: row.get("width")?,
            height: row.get("height")?,
            steps: row.get("steps")?,
            cfg: row.get("cfg")?,
            sampler: row.get("sampler")?,
            scheduler: row.get("scheduler")?,
        },
        gacha: match row.get::<_, String>("order_kind")?.as_str() {
            "edit" => None,
            _ => Some(Gacha {
                cut: row.get("cut")?,
            }),
        },
        inputs: json(row, "inputs")?,
        strength: row.get("strength")?,
        masked: row
            .get::<_, Option<f64>>("strength")?
            .map(|_| row.get::<_, bool>("masked"))
            .transpose()?,
        tool,
        tool_options: match row.get::<_, Option<String>>("tool_options")? {
            Some(_) => json(row, "tool_options")?,
            None => crate::orders::ToolOptions::default(),
        },
        edit_options: match row.get::<_, Option<String>>("edit_options")? {
            Some(_) => json(row, "edit_options")?,
            None => crate::orders::EditOptions::default(),
        },
        controlnets: json(row, "controlnets")?,
    })
}

/// The word the database keeps the family of `recipe` by: none for the work of a tool.
fn family_word(recipe: &Recipe) -> String {
    recipe.family.map(word).unwrap_or_default()
}

/// Adds a gacha of `recipe` with a waiting candidate for each of `seeds`, asked for at `now`,
/// and answers with its id.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn add_gacha(conn: &mut Connection, recipe: &Recipe, seeds: &[u64], now: i64) -> Result<i64> {
    let tx = conn.transaction()?;
    let settings = &recipe.settings;
    tx.execute(
        "INSERT INTO orders (model, family, positive, negative, width, height, steps, cfg, \
         sampler, scheduler, cut, created, positive_sent, negative_sent, loras) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            recipe.model,
            family_word(recipe),
            recipe.positive,
            recipe.negative,
            settings.width,
            settings.height,
            settings.steps,
            settings.cfg,
            settings.sampler,
            settings.scheduler,
            // an edit runs the whole schedule
            recipe.gacha.map_or(1.0, |gacha| gacha.cut),
            now,
            recipe.sent.positive,
            recipe.sent.negative,
            serde_json::to_string(&recipe.loras).unwrap_or_default()
        ],
    )?;
    let order = tx.last_insert_rowid();
    insert_controlnets(&tx, order, &recipe.controlnets)?;
    {
        let mut add = tx.prepare(
            "INSERT INTO jobs (order_id, kind, seed, state, created) \
             VALUES (?1, 'draft', ?2, 'waiting', ?3)",
        )?;
        for seed in seeds {
            add.execute(params![order, seed.cast_signed(), now])?;
        }
    }
    crate::history::record(&tx, recipe, seeds, order, now)?;
    tx.commit()?;
    Ok(order)
}

/// Asks for the finished picture of candidate `candidate` at `now`, and answers with its id
/// and whether it was added: one asked for before that is still to be drawn or was drawn is
/// the one answered.
///
/// # Errors
///
/// [`Refused::NotFound`] when there is no such candidate, [`Refused::Conflict`] when it is not
/// drawn, and [`Refused::Failed`] when the database fails.
pub fn add_final(conn: &mut Connection, candidate: i64, now: i64) -> Result<(i64, bool)> {
    let tx = conn.transaction()?;
    let found = tx
        .query_row(
            "SELECT order_id, seed, state FROM jobs WHERE id = ?1 AND kind = 'draft'",
            [candidate],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, i64>(1)?,
                    named::<State>(row, "state")?,
                ))
            },
        )
        .optional()?;
    let Some((order, seed, state)) = found else {
        return Err(Refused::NotFound(format!(
            "there is no candidate {candidate}"
        )));
    };
    if state != State::Done {
        return Err(Refused::Conflict(format!(
            "candidate {candidate} is {}, not drawn",
            word(state)
        )));
    }
    let asked = tx
        .query_row(
            "SELECT id FROM jobs WHERE kind = 'final' AND source = ?1 \
             AND state IN ('waiting', 'running', 'done') ORDER BY id DESC LIMIT 1",
            [candidate],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(id) = asked {
        return Ok((id, false));
    }
    tx.execute(
        "INSERT INTO jobs (order_id, kind, seed, source, state, created) \
         VALUES (?1, 'final', ?2, ?3, 'waiting', ?4)",
        params![order, seed, candidate, now],
    )?;
    let id = tx.last_insert_rowid();
    tx.commit()?;
    Ok((id, true))
}

/// The jobs still to be drawn.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn open_jobs(conn: &Connection) -> Result<Vec<Open>> {
    let mut found = conn.prepare(
        "SELECT id, kind, state FROM jobs WHERE state IN ('waiting', 'running') ORDER BY id",
    )?;
    let open = found
        .query_map([], |row| {
            Ok(Open {
                id: row.get("id")?,
                kind: named(row, "kind")?,
                state: named(row, "state")?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(open)
}

/// The job `id`, if it is there.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn job(conn: &Connection, id: i64) -> Result<Option<Job>> {
    let job = conn
        .query_row(
            &format!(
                "SELECT j.id, j.order_id, j.kind, j.state, j.seed, {RECIPE} \
                 FROM jobs j JOIN orders o ON o.id = j.order_id WHERE j.id = ?1"
            ),
            [id],
            |row| {
                Ok(Job {
                    id: row.get("id")?,
                    order: row.get("order_id")?,
                    kind: named(row, "kind")?,
                    state: named(row, "state")?,
                    seed: seed(row, "seed")?,
                    recipe: recipe(row)?,
                })
            },
        )
        .optional()?;
    Ok(job)
}

/// Has job `id` be drawn from `now`, if it is still to be: answers whether it is.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn start(conn: &Connection, id: i64, now: i64) -> Result<bool> {
    let changed = conn.execute(
        "UPDATE jobs SET state = 'running', started = coalesce(started, ?2) \
         WHERE id = ?1 AND state IN ('waiting', 'running')",
        params![id, now],
    )?;
    Ok(changed == 1)
}

/// Ends job `id` at `now`, drawn or failed for the reason told, if it is being drawn: answers
/// whether it was.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn finish(
    conn: &Connection,
    id: i64,
    outcome: std::result::Result<(), String>,
    now: i64,
) -> Result<bool> {
    let (state, error) = match outcome {
        Ok(()) => (State::Done, None),
        Err(why) => (State::Failed, Some(why)),
    };
    let changed = conn.execute(
        "UPDATE jobs SET state = ?2, error = ?3, finished = ?4 WHERE id = ?1 AND state = 'running'",
        params![id, word(state), error, now],
    )?;
    Ok(changed == 1)
}

/// Cancels those of jobs `ids` still to be drawn, at `now`, and answers with them.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn cancel(conn: &Connection, ids: &[i64], now: i64) -> Result<Vec<i64>> {
    let mut cancel = conn.prepare(
        "UPDATE jobs SET state = 'cancelled', finished = ?2 \
         WHERE id = ?1 AND state IN ('waiting', 'running')",
    )?;
    let mut cancelled = Vec::new();
    for id in ids {
        if cancel.execute(params![id, now])? == 1 {
            cancelled.push(*id);
        }
    }
    Ok(cancelled)
}

/// Jobs removed by [`delete_with_pruned`] alongside any unreferenced `control_images` pruned
/// with their deleted orders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deleted {
    pub jobs: Vec<(i64, Kind)>,
    pub control_images: Vec<i64>,
}

/// Takes jobs `ids` out, with the orders left without a job and any `control_images` they alone
/// referenced, and answers with the deleted jobs and pruned control image ids.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn delete_with_pruned(conn: &mut Connection, ids: &[i64]) -> Result<Deleted> {
    let tx = conn.transaction()?;
    let mut jobs = Vec::new();
    {
        let mut take = tx.prepare("DELETE FROM jobs WHERE id = ?1 RETURNING kind")?;
        for id in ids {
            if let Some(kind) = take.query_row([id], |row| named(row, "kind")).optional()? {
                jobs.push((*id, kind));
            }
        }
    }
    let candidates: Vec<i64> = {
        let mut find = tx.prepare(
            "SELECT DISTINCT c.image_id FROM order_controlnets c \
             WHERE NOT EXISTS (SELECT 1 FROM jobs j WHERE j.order_id = c.order_id)",
        )?;
        find.query_map([], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?
    };
    tx.execute(
        "DELETE FROM orders WHERE NOT EXISTS (SELECT 1 FROM jobs WHERE order_id = orders.id)",
        [],
    )?;
    let control_images = prune_control_images(&tx, Some(&candidates), None)?;
    tx.commit()?;
    Ok(Deleted {
        jobs,
        control_images,
    })
}

/// Takes jobs `ids` out, with the orders left without a job, and answers with those that were
/// there and what each drew.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn delete(conn: &mut Connection, ids: &[i64]) -> Result<Vec<(i64, Kind)>> {
    Ok(delete_with_pruned(conn, ids)?.jobs)
}

/// What the job last given to `ComfyUI` had it hold (the models of a family, or a tool), if
/// any was given.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn last_holds(conn: &Connection) -> Result<Option<Holds>> {
    let holds = conn
        .query_row(
            "SELECT o.family, o.tool FROM jobs j JOIN orders o ON o.id = j.order_id \
             WHERE j.started IS NOT NULL ORDER BY j.started DESC, j.id DESC LIMIT 1",
            [],
            |row| {
                Ok(match row.get::<_, Option<String>>("tool")? {
                    Some(_) => Holds::Tool(named(row, "tool")?),
                    None => Holds::Family(named(row, "family")?),
                })
            },
        )
        .optional()?;
    Ok(holds)
}

/// Whether order `id` has a job still to be drawn.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn order_open(conn: &Connection, id: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM jobs WHERE order_id = ?1 \
         AND state IN ('waiting', 'running'))",
        [id],
        |row| row.get(0),
    )?)
}

/// Those who hold the queue, in the order they began to.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn holds(conn: &Connection) -> Result<crate::hold::Holds> {
    let all = conn
        .prepare("SELECT by, reason, since, until FROM holds ORDER BY position")?
        .query_map([], |row| {
            let unix = |column: &str| row.get::<_, i64>(column).map(i64::cast_unsigned);
            Ok(crate::hold::Hold {
                by: row.get("by")?,
                reason: row.get("reason")?,
                since_unix: unix("since")?,
                until_unix: row.get::<_, Option<i64>>("until")?.map(i64::cast_unsigned),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(crate::hold::Holds::of(all))
}

/// Keeps `holds` in the place of those kept before, whole or not at all.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn keep_holds(conn: &Connection, holds: &crate::hold::Holds) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM holds", [])?;
    {
        let mut add = tx.prepare(
            "INSERT INTO holds (position, by, reason, since, until) VALUES (?1, ?2, ?3, ?4, ?5)",
        )?;
        for (position, hold) in holds.all().iter().enumerate() {
            add.execute(params![
                i64::try_from(position).unwrap_or(i64::MAX),
                hold.by,
                hold.reason,
                hold.since_unix.cast_signed(),
                hold.until_unix.map(u64::cast_signed)
            ])?;
        }
    }
    tx.commit()?;
    Ok(())
}

/// The ids of the candidates of gacha `id`, which is not there when it has none.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn candidates(conn: &Connection, id: i64) -> Result<Vec<i64>> {
    let mut found =
        conn.prepare("SELECT id FROM jobs WHERE order_id = ?1 AND kind = 'draft' ORDER BY id")?;
    let ids = found
        .query_map([id], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(ids)
}

/// What job `id` draws and where it stands, if it is there.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn kind(conn: &Connection, id: i64) -> Result<Option<(Kind, State)>> {
    let found = conn
        .query_row("SELECT kind, state FROM jobs WHERE id = ?1", [id], |row| {
            Ok((named(row, "kind")?, named(row, "state")?))
        })
        .optional()?;
    Ok(found)
}

/// Gacha `id` and its candidates, if it is there.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn gacha(conn: &Connection, id: i64) -> Result<Option<GachaView>> {
    let order = conn
        .query_row(
            &format!(
                "SELECT o.id, o.created, {RECIPE} FROM orders o WHERE o.id = ?1 AND o.kind = 'gacha'"
            ),
            [id],
            |row| Ok((row.get::<_, i64>("created")?, recipe(row)?)),
        )
        .optional()?;
    let Some((created, recipe)) = order else {
        return Ok(None);
    };
    let mut found = conn.prepare(
        "SELECT j.id, j.seed, j.state, j.error, j.started, j.finished, \
         f.id AS final_id, f.state AS final_state \
         FROM jobs j LEFT JOIN jobs f ON f.id = \
         (SELECT max(id) FROM jobs WHERE kind = 'final' AND source = j.id) \
         WHERE j.order_id = ?1 AND j.kind = 'draft' ORDER BY j.id",
    )?;
    let candidates: Vec<Candidate> = found
        .query_map([id], |row| {
            let finished_picture = match row.get::<_, Option<i64>>("final_id")? {
                Some(id) => Some(Mark {
                    id,
                    state: named(row, "final_state")?,
                }),
                None => None,
            };
            Ok(Candidate {
                id: row.get("id")?,
                seed: seed(row, "seed")?,
                state: named(row, "state")?,
                error: row.get("error")?,
                started: row.get("started")?,
                finished: row.get("finished")?,
                finished_picture,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    // an order whose candidates were deleted is left only to its finished pictures
    if candidates.is_empty() {
        return Ok(None);
    }
    Ok(Some(GachaView {
        id,
        created,
        recipe,
        candidates,
    }))
}

/// The gachas asked for before gacha `before` (or all), the last first, at most `limit`.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn gachas(conn: &Connection, before: Option<i64>, limit: u32) -> Result<Vec<GachaView>> {
    let mut found = conn.prepare(
        "SELECT DISTINCT order_id FROM jobs WHERE kind = 'draft' AND order_id < ?1 \
         ORDER BY order_id DESC LIMIT ?2",
    )?;
    let ids: Vec<i64> = found
        .query_map(params![before.unwrap_or(i64::MAX), limit], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut gachas = Vec::with_capacity(ids.len());
    for id in ids {
        gachas.extend(gacha(conn, id)?);
    }
    Ok(gachas)
}

/// Finished picture `id`, if it is there.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn final_view(conn: &Connection, id: i64) -> Result<Option<FinalView>> {
    Ok(finals_where(conn, "j.id = ?1", params![id])?.pop())
}

/// What made a finished picture, as [`finals_where`] tells it of the job `j` and its order `o`.
const MADE: &str = "CASE WHEN j.order_id IS NULL THEN 'import' ELSE o.kind END";

/// The finished pictures asked for before `before` (or all), the last first, at most `limit`.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn finals(
    conn: &Connection,
    before: Option<i64>,
    limit: u32,
    kind: Option<Made>,
) -> Result<Vec<FinalView>> {
    finals_where(
        conn,
        &format!("j.id < ?1 AND (?3 IS NULL OR {MADE} = ?3) ORDER BY j.id DESC LIMIT ?2"),
        params![before.unwrap_or(i64::MAX), limit, kind.map(word)],
    )
}

/// The finished pictures of the album that bear every label of `labels` and were made as `kind`
/// tells (all when not told), the last put in first, from `offset` on, at most `limit`; and
/// how many there are in all.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn album_finals(
    conn: &Connection,
    labels: &[i64],
    kind: Option<Made>,
    offset: u32,
    limit: u32,
) -> Result<(Vec<FinalView>, u64)> {
    let ids = serde_json::to_string(labels).unwrap_or_else(|_| "[]".to_owned());
    let chosen = format!(
        "j.id IN (SELECT a.picture FROM album a WHERE (SELECT count(*) FROM album_labels l \
         WHERE l.picture = a.picture AND l.label_id IN (SELECT value FROM json_each(?1))) \
         = json_array_length(?1)) AND (?2 IS NULL OR {MADE} = ?2)"
    );
    let total: i64 = conn.query_row(
        &format!(
            "SELECT count(*) FROM jobs j LEFT JOIN orders o ON o.id = j.order_id \
             WHERE j.kind = 'final' AND {chosen}"
        ),
        params![ids, kind.map(word)],
        |row| row.get(0),
    )?;
    let finals = finals_where(
        conn,
        &format!(
            "{chosen} ORDER BY (SELECT added FROM album WHERE picture = j.id) DESC, j.id DESC \
             LIMIT ?3 OFFSET ?4"
        ),
        params![ids, kind.map(word), limit, offset],
    )?;
    Ok((finals, total.cast_unsigned()))
}

/// The finished pictures `condition` (on the job `j` and its order `o`) chooses, with
/// `values` for its parameters.
fn finals_where(
    conn: &Connection,
    condition: &str,
    values: impl rusqlite::Params,
) -> Result<Vec<FinalView>> {
    let mut found = conn.prepare(&format!(
        "SELECT j.id, j.order_id, j.source, j.seed, j.state, j.error, j.created, j.started, \
         j.finished, {RECIPE}, {MADE} AS made, i.name, \
         coalesce(i.width, o.width) AS picture_width, \
         coalesce(i.height, o.height) AS picture_height, \
         CASE WHEN EXISTS (SELECT 1 FROM jobs d WHERE d.order_id = o.id AND d.kind = 'draft') \
         THEN o.id END AS gacha, \
         (SELECT added FROM album WHERE picture = j.id) AS album_added, \
         (SELECT json_group_array(json_array(id, name)) FROM (SELECT l.id, l.name \
          FROM album_labels a JOIN labels l ON l.id = a.label_id WHERE a.picture = j.id \
          ORDER BY l.folded, l.id)) AS album_labels \
         FROM jobs j LEFT JOIN orders o ON o.id = j.order_id LEFT JOIN imports i ON i.job = j.id \
         WHERE j.kind = 'final' AND {condition}"
    ))?;
    let finals = found
        .query_map(values, |row| {
            let ordered = row.get::<_, Option<i64>>("order_id")?.is_some();
            let id: i64 = row.get("id")?;
            let added: Option<i64> = row.get("album_added")?;
            let labels: Vec<(i64, String)> = json(row, "album_labels")?;
            Ok(FinalView {
                id,
                kind: named(row, "made")?,
                gacha: row.get("gacha")?,
                candidate: row.get("source")?,
                seed: seed(row, "seed")?,
                state: named(row, "state")?,
                error: row.get("error")?,
                created: row.get("created")?,
                started: row.get("started")?,
                finished: row.get("finished")?,
                width: row.get("picture_width")?,
                height: row.get("picture_height")?,
                name: row.get("name")?,
                recipe: if ordered { Some(recipe(row)?) } else { None },
                album: added.is_some(),
                added,
                labels: labels
                    .into_iter()
                    .map(|(id, name)| crate::album::Tag { id, name })
                    .collect(),
                picture: format!("/api/finals/{id}/picture"),
                small: format!("/api/finals/{id}/small"),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(finals)
}

/// Adds an edit of `recipe` with a waiting finished picture for each of `seeds`, asked for at
/// `now`, and answers with its id.
///
/// # Errors
///
/// [`Refused::NotFound`] when an input is no finished picture of the shelf,
/// [`Refused::Conflict`] when one is not drawn, and [`Refused::Failed`] when the database fails.
pub fn add_edit(conn: &mut Connection, recipe: &Recipe, seeds: &[u64], now: i64) -> Result<i64> {
    add_made(conn, recipe, None, seeds, now)
}

/// Adds an inpaint of `recipe`, drawn where `mask` paints, with a waiting finished picture for
/// each of `seeds`, asked for at `now`, and answers with its id: an edit with its mask.
///
/// # Errors
///
/// As [`add_edit`].
pub fn add_inpaint(
    conn: &mut Connection,
    recipe: &Recipe,
    mask: &[u8],
    seeds: &[u64],
    now: i64,
) -> Result<i64> {
    add_made(conn, recipe, Some(mask), seeds, now)
}

/// The mask of inpaint `order`, if it is one.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn mask(conn: &Connection, order: i64) -> Result<Option<Vec<u8>>> {
    Ok(conn
        .query_row(
            "SELECT png FROM order_masks WHERE order_id = ?1",
            [order],
            |row| row.get(0),
        )
        .optional()?)
}

/// Adds an edit of `recipe`, of `mask` when it is an inpaint: see [`add_edit`].
fn add_made(
    conn: &mut Connection,
    recipe: &Recipe,
    mask: Option<&[u8]>,
    seeds: &[u64],
    now: i64,
) -> Result<i64> {
    let tx = conn.transaction()?;
    let order = add_made_in(&tx, recipe, mask, seeds, now)?;
    tx.commit()?;
    Ok(order)
}

/// Adds an edit of `recipe` as [`add_made`] does, in the transaction `tx` the caller commits.
///
/// # Errors
///
/// As [`add_edit`].
pub fn add_made_in(
    tx: &Connection,
    recipe: &Recipe,
    mask: Option<&[u8]>,
    seeds: &[u64],
    now: i64,
) -> Result<i64> {
    for input in &recipe.inputs {
        let found = tx
            .query_row(
                "SELECT state FROM jobs WHERE id = ?1 AND kind = 'final'",
                [input],
                |row| named::<State>(row, "state"),
            )
            .optional()?;
        match found {
            None => {
                return Err(Refused::NotFound(format!(
                    "inputs: there is no finished picture {input}"
                )));
            }
            Some(State::Done) => {}
            Some(state) => {
                return Err(Refused::Conflict(format!(
                    "inputs: picture {input} is {}, not drawn",
                    word(state)
                )));
            }
        }
    }
    let settings = &recipe.settings;
    tx.execute(
        "INSERT INTO orders (model, family, positive, negative, width, height, steps, cfg, \
         sampler, scheduler, cut, created, positive_sent, negative_sent, loras, kind, \
         strength, tool, tool_options, edit_options) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1.0, ?11, ?12, ?13, ?14, 'edit', ?15, \
         ?16, ?17, ?18)",
        params![
            recipe.model,
            family_word(recipe),
            recipe.positive,
            recipe.negative,
            settings.width,
            settings.height,
            settings.steps,
            settings.cfg,
            settings.sampler,
            settings.scheduler,
            now,
            recipe.sent.positive,
            recipe.sent.negative,
            serde_json::to_string(&recipe.loras).unwrap_or_default(),
            recipe.strength,
            recipe.tool.map(word),
            (!recipe.tool_options.is_empty())
                .then(|| serde_json::to_string(&recipe.tool_options).unwrap_or_default()),
            (!recipe.edit_options.is_empty())
                .then(|| serde_json::to_string(&recipe.edit_options).unwrap_or_default())
        ],
    )?;
    let order = tx.last_insert_rowid();
    insert_controlnets(tx, order, &recipe.controlnets)?;
    if let Some(mask) = mask {
        tx.execute(
            "INSERT INTO order_masks (order_id, png) VALUES (?1, ?2)",
            params![order, mask],
        )?;
    }
    {
        let mut input = tx.prepare(
            "INSERT INTO order_inputs (order_id, position, picture) VALUES (?1, ?2, ?3)",
        )?;
        for (position, picture) in recipe.inputs.iter().enumerate() {
            let position = i64::try_from(position).unwrap_or(i64::MAX);
            input.execute(params![order, position, picture])?;
        }
        let mut add = tx.prepare(
            "INSERT INTO jobs (order_id, kind, seed, state, created) \
             VALUES (?1, 'final', ?2, 'waiting', ?3)",
        )?;
        for seed in seeds {
            add.execute(params![order, seed.cast_signed(), now])?;
        }
    }
    // the history holds prompts, which the work of a tool is asked for without
    if recipe.tool.is_none() {
        crate::history::record(tx, recipe, seeds, order, now)?;
    }
    Ok(order)
}

/// Edit `id` and its finished pictures, if it is there.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn edit_view(conn: &Connection, id: i64) -> Result<Option<EditView>> {
    let order = conn
        .query_row(
            &format!(
                "SELECT o.id, o.created, {RECIPE} FROM orders o WHERE o.id = ?1 AND o.kind = 'edit'"
            ),
            [id],
            |row| Ok((row.get::<_, i64>("created")?, recipe(row)?)),
        )
        .optional()?;
    let Some((created, recipe)) = order else {
        return Ok(None);
    };
    let finals = finals_where(conn, "j.order_id = ?1 ORDER BY j.id", params![id])?;
    Ok(Some(EditView {
        id,
        created,
        recipe,
        finals,
    }))
}

/// Keeps a picture the user brought, named `name`, of `size`, at `now`, as a finished picture
/// of no order, and answers with its id.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn import(conn: &mut Connection, name: &str, size: (u32, u32), now: i64) -> Result<i64> {
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO jobs (kind, seed, state, created, finished) VALUES ('final', 0, 'done', ?1, ?1)",
        [now],
    )?;
    let id = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO imports (job, name, width, height) VALUES (?1, ?2, ?3, ?4)",
        params![id, name, size.0, size.1],
    )?;
    tx.commit()?;
    Ok(id)
}

/// The names of the characters that hold finished picture `picture`.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn holders(conn: &Connection, picture: i64) -> Result<Vec<String>> {
    let names = conn
        .prepare_cached(
            "SELECT DISTINCT c.name FROM character_pictures p \
             JOIN characters c ON c.id = p.character_id WHERE p.picture = ?1 ORDER BY c.name",
        )?
        .query_map([picture], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(names)
}

/// The edit still to be made that takes finished picture `picture`, if one does.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn needed(conn: &Connection, picture: i64) -> Result<Option<i64>> {
    Ok(conn
        .query_row(
            "SELECT i.order_id FROM order_inputs i JOIN jobs j ON j.order_id = i.order_id \
             WHERE i.picture = ?1 AND j.state IN ('waiting', 'running') LIMIT 1",
            [picture],
            |row| row.get(0),
        )
        .optional()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use image_desk_catalog::Family;

    fn recipe(family: Family) -> Recipe {
        Recipe {
            model: "one".into(),
            family: Some(family),
            positive: "a lighthouse on a cliff".into(),
            negative: "blurry".into(),
            sent: Prompts {
                positive: "a lighthouse \\(on a cliff\\)".into(),
                negative: "blurry".into(),
            },
            loras: vec![crate::orders::Used {
                name: "sea".into(),
                file: "loras/image-desk/civitai-1.safetensors".into(),
                strength: 0.8,
            }],
            settings: Settings {
                width: 832,
                height: 1216,
                steps: 10,
                cfg: 1.0,
                sampler: "euler".into(),
                scheduler: "simple".into(),
            },
            gacha: Some(Gacha { cut: 0.4 }),
            inputs: Vec::new(),
            strength: None,
            masked: None,
            tool: None,
            tool_options: crate::orders::ToolOptions::default(),
            edit_options: crate::orders::EditOptions::default(),
            controlnets: Vec::new(),
        }
    }

    /// The recipe of an edit of `inputs`.
    fn edit_recipe(inputs: Vec<i64>) -> Recipe {
        let prompt = "make <Picture 1> a night scene";
        Recipe {
            model: "editor".into(),
            family: Some(Family::PH3Image),
            positive: prompt.into(),
            negative: String::new(),
            sent: Prompts {
                positive: prompt.into(),
                negative: String::new(),
            },
            loras: Vec::new(),
            settings: Settings {
                width: 1024,
                height: 1344,
                steps: 8,
                cfg: 1.0,
                sampler: "euler".into(),
                scheduler: "simple".into(),
            },
            gacha: None,
            inputs,
            strength: None,
            masked: None,
            tool: None,
            tool_options: crate::orders::ToolOptions::default(),
            edit_options: crate::orders::EditOptions::default(),
            controlnets: Vec::new(),
        }
    }

    /// A database with a gacha whose first candidate and its finished picture are drawn: the
    /// gacha, and the finished picture.
    fn with_final() -> (Connection, i64, i64) {
        let (mut conn, gacha) = with_gacha();
        let candidate = candidates(&conn, gacha).unwrap()[0];
        drawn(&conn, candidate);
        let (id, _) = add_final(&mut conn, candidate, 400).unwrap();
        drawn(&conn, id);
        (conn, gacha, id)
    }

    #[test]
    fn an_inpaint_keeps_its_mask_and_its_strength_and_is_drawn_as_a_finished_picture() {
        let (mut conn, _, picture) = with_final();
        let asked = Recipe {
            strength: Some(0.6),
            masked: Some(true),
            inputs: vec![picture],
            gacha: None,
            ..recipe(Family::Sdxl)
        };
        let edit = add_inpaint(&mut conn, &asked, b"a mask", &[5], 600).unwrap();
        let view = edit_view(&conn, edit).unwrap().unwrap();
        assert_eq!((&view.recipe, view.finals[0].kind), (&asked, Made::Edit));
        let job = job(&conn, view.finals[0].id).unwrap().unwrap();
        assert_eq!((job.order, job.recipe.strength), (edit, Some(0.6)));
        assert_eq!(mask(&conn, edit).unwrap(), Some(b"a mask".to_vec()));
        assert_eq!(mask(&conn, view.finals[0].id + 100).unwrap(), None);
        let told = serde_json::to_value(&view.recipe).unwrap();
        assert_eq!(told["strength"], 0.6);
        assert!(
            serde_json::to_value(recipe(Family::Sdxl))
                .unwrap()
                .get("strength")
                .is_none()
        );
    }

    #[test]
    fn a_picture_brought_is_on_the_shelf_as_a_finished_picture_of_no_order() {
        let mut conn = db::memory();
        let id = import(&mut conn, "lighthouse.jpg", (640, 480), 50).unwrap();
        let view = final_view(&conn, id).unwrap().unwrap();
        assert_eq!(
            (
                view.kind,
                view.state,
                view.name.as_deref(),
                view.width,
                view.height
            ),
            (Made::Import, State::Done, Some("lighthouse.jpg"), 640, 480)
        );
        assert_eq!(
            (view.recipe, view.gacha, view.created, view.finished),
            (None, None, 50, Some(50))
        );
        assert!(open_jobs(&conn).unwrap().is_empty());
        let told = serde_json::to_value(final_view(&conn, id).unwrap().unwrap()).unwrap();
        assert_eq!(
            (&told["kind"], &told["recipe"]),
            (&serde_json::json!("import"), &serde_json::Value::Null)
        );
    }

    #[test]
    fn an_edit_waits_with_a_finished_picture_for_each_seed_drawn_as_one() {
        let (mut conn, gacha_id, picture) = with_final();
        let brought = import(&mut conn, "a.png", (512, 512), 500).unwrap();
        let recipe = edit_recipe(vec![picture, brought]);
        let edit = add_edit(&mut conn, &recipe, &[5, 6], 600).unwrap();
        let view = edit_view(&conn, edit).unwrap().unwrap();
        assert_eq!((view.id, view.created, &view.recipe), (edit, 600, &recipe));
        let made: Vec<(Made, u64, State, Option<i64>)> = view
            .finals
            .iter()
            .map(|made| (made.kind, made.seed, made.state, made.gacha))
            .collect();
        assert_eq!(
            made,
            [
                (Made::Edit, 5, State::Waiting, None),
                (Made::Edit, 6, State::Waiting, None)
            ]
        );
        assert_eq!((view.finals[0].width, view.finals[0].height), (1024, 1344));
        let job = job(&conn, view.finals[0].id).unwrap().unwrap();
        assert_eq!((job.kind, job.recipe), (Kind::Final, recipe));
        assert_eq!(gacha(&conn, edit).unwrap(), None, "an edit is no gacha");
        assert_eq!(
            edit_view(&conn, gacha_id).unwrap(),
            None,
            "nor a gacha an edit"
        );
        let told = serde_json::to_value(&view).unwrap();
        assert_eq!(
            told["recipe"]["inputs"],
            serde_json::json!([picture, brought])
        );
        assert_eq!(told["recipe"]["gacha"], serde_json::Value::Null);
    }

    #[test]
    fn an_edit_is_made_only_from_finished_pictures_drawn() {
        let (mut conn, gacha_id, picture) = with_final();
        let candidate = candidates(&conn, gacha_id).unwrap()[1];
        let waiting = add_edit(&mut conn, &edit_recipe(vec![picture]), &[5], 600).unwrap();
        let undrawn = edit_view(&conn, waiting).unwrap().unwrap().finals[0].id;
        for (inputs, not_there) in [
            (vec![999], true),
            (vec![picture, candidate], true),
            (vec![undrawn], false),
        ] {
            let refused = add_edit(&mut conn, &edit_recipe(inputs.clone()), &[1], 700).unwrap_err();
            match refused {
                Refused::NotFound(_) if not_there => {}
                Refused::Conflict(_) if !not_there => {}
                other => panic!("{inputs:?}: {other:?}"),
            }
        }
        assert_eq!(
            finals(&conn, None, 10, None).unwrap().len(),
            2,
            "nothing was added"
        );
    }

    #[test]
    fn the_shelf_is_listed_the_newest_first_of_every_kind_or_of_one() {
        let (mut conn, _, picture) = with_final();
        let brought = import(&mut conn, "a.png", (512, 512), 500).unwrap();
        let edit = add_edit(&mut conn, &edit_recipe(vec![picture]), &[5], 600).unwrap();
        let made = edit_view(&conn, edit).unwrap().unwrap().finals[0].id;
        let listed = |kind| -> Vec<i64> {
            finals(&conn, None, 10, kind)
                .unwrap()
                .iter()
                .map(|view| view.id)
                .collect()
        };
        assert_eq!(listed(None), [made, brought, picture]);
        assert_eq!(listed(Some(Made::Gacha)), [picture]);
        assert_eq!(listed(Some(Made::Edit)), [made]);
        assert_eq!(listed(Some(Made::Import)), [brought]);
        let before: Vec<i64> = finals(&conn, Some(made), 1, None)
            .unwrap()
            .iter()
            .map(|view| view.id)
            .collect();
        assert_eq!(before, [brought]);
    }

    #[test]
    fn a_picture_an_edit_still_to_be_made_takes_is_kept_and_named_by_it_after() {
        let (mut conn, _, picture) = with_final();
        let edit = add_edit(&mut conn, &edit_recipe(vec![picture]), &[5], 600).unwrap();
        assert_eq!(needed(&conn, picture).unwrap(), Some(edit));
        let made = edit_view(&conn, edit).unwrap().unwrap().finals[0].id;
        drawn(&conn, made);
        assert_eq!(needed(&conn, picture).unwrap(), None);
        delete(&mut conn, &[picture]).unwrap();
        assert_eq!(final_view(&conn, picture).unwrap(), None);
        assert_eq!(
            edit_view(&conn, edit).unwrap().unwrap().recipe.inputs,
            [picture]
        );
        // an edit whose pictures are all deleted is gone with its inputs
        delete(&mut conn, &[made]).unwrap();
        assert_eq!(edit_view(&conn, edit).unwrap(), None);
        let inputs: i64 = conn
            .query_row("SELECT count(*) FROM order_inputs", [], |row| row.get(0))
            .unwrap();
        assert_eq!(inputs, 0);
    }

    /// A database with a gacha of three candidates, seeds 7 to 9, asked for at 100.
    fn with_gacha() -> (Connection, i64) {
        let mut conn = db::memory();
        let gacha = add_gacha(&mut conn, &recipe(Family::Anima), &[7, 8, 9], 100).unwrap();
        (conn, gacha)
    }

    fn states(conn: &Connection, gacha_id: i64) -> Vec<State> {
        let gacha = gacha(conn, gacha_id).unwrap().unwrap();
        gacha.candidates.iter().map(|c| c.state).collect()
    }

    /// Draws candidate `id` of the database to its end.
    fn drawn(conn: &Connection, id: i64) {
        assert!(start(conn, id, 200).unwrap());
        assert!(finish(conn, id, Ok(()), 300).unwrap());
    }

    #[test]
    fn a_gacha_waits_with_a_candidate_for_each_seed_and_keeps_its_recipe() {
        let (conn, id) = with_gacha();
        let gacha = gacha(&conn, id).unwrap().expect("the gacha is there");
        assert_eq!(gacha.id, id);
        assert_eq!(gacha.created, 100);
        assert_eq!(gacha.recipe, recipe(Family::Anima));
        let seeds: Vec<u64> = gacha.candidates.iter().map(|c| c.seed).collect();
        assert_eq!(seeds, [7, 8, 9]);
        assert!(
            gacha
                .candidates
                .iter()
                .all(|c| c.state == State::Waiting && c.error.is_none() && c.started.is_none())
        );
        let open: Vec<i64> = open_jobs(&conn).unwrap().iter().map(|job| job.id).collect();
        let ids: Vec<i64> = gacha.candidates.iter().map(|c| c.id).collect();
        assert_eq!(open, ids);
        assert_eq!(candidates(&conn, id).unwrap(), ids);
    }

    #[test]
    fn an_order_of_an_earlier_build_is_sent_its_prompts_as_they_were_written() {
        let mut conn = db::memory();
        let id = add_gacha(&mut conn, &recipe(Family::Sdxl), &[1], 1).unwrap();
        // as the build before the prompts were written for the family kept them
        conn.execute(
            "UPDATE orders SET positive_sent = NULL, negative_sent = NULL WHERE id = ?1",
            [id],
        )
        .unwrap();
        let kept = gacha(&conn, id).unwrap().unwrap().recipe;
        assert_eq!(
            kept.sent,
            Prompts {
                positive: "a lighthouse on a cliff".into(),
                negative: "blurry".into(),
            }
        );
        let job = job(&conn, candidates(&conn, id).unwrap()[0])
            .unwrap()
            .unwrap();
        assert_eq!(job.recipe.sent, kept.sent, "the worker draws it so as well");
    }

    #[test]
    fn seeds_beyond_what_a_signed_number_holds_are_kept_as_they_are() {
        let mut conn = db::memory();
        let id = add_gacha(&mut conn, &recipe(Family::Sdxl), &[u64::MAX], 1).unwrap();
        assert_eq!(
            gacha(&conn, id).unwrap().unwrap().candidates[0].seed,
            u64::MAX
        );
    }

    #[test]
    fn a_job_is_drawn_from_waiting_to_its_end_once() {
        let (conn, id) = with_gacha();
        let first = candidates(&conn, id).unwrap()[0];
        assert!(start(&conn, first, 200).unwrap());
        assert!(
            start(&conn, first, 250).unwrap(),
            "taken up again after a restart"
        );
        let taken = job(&conn, first).unwrap().unwrap();
        assert_eq!(
            (taken.kind, taken.state, taken.seed),
            (Kind::Draft, State::Running, 7)
        );
        assert_eq!(taken.recipe, recipe(Family::Anima));
        assert!(finish(&conn, first, Err("CUDA out of memory".into()), 300).unwrap());
        assert!(
            !finish(&conn, first, Ok(()), 400).unwrap(),
            "it ended already"
        );
        assert!(!start(&conn, first, 500).unwrap());
        let candidate = &gacha(&conn, id).unwrap().unwrap().candidates[0];
        assert_eq!(candidate.state, State::Failed);
        assert_eq!(candidate.error.as_deref(), Some("CUDA out of memory"));
        assert_eq!(
            (candidate.started, candidate.finished),
            (Some(200), Some(300))
        );
        assert_eq!(job(&conn, 999).unwrap(), None);
    }

    #[test]
    fn cancelling_ends_the_jobs_still_to_be_drawn_and_leaves_the_others() {
        let (conn, id) = with_gacha();
        let ids = candidates(&conn, id).unwrap();
        drawn(&conn, ids[0]);
        assert!(start(&conn, ids[1], 200).unwrap());
        assert_eq!(cancel(&conn, &ids, 400).unwrap(), &ids[1..]);
        assert_eq!(
            states(&conn, id),
            [State::Done, State::Cancelled, State::Cancelled]
        );
        assert!(
            !finish(&conn, ids[1], Ok(()), 500).unwrap(),
            "a late picture is not kept"
        );
        assert!(cancel(&conn, &ids, 600).unwrap().is_empty());
        assert!(open_jobs(&conn).unwrap().is_empty());
    }

    #[test]
    fn a_finished_picture_is_asked_from_a_drawn_candidate_once_and_drawn_as_it_was() {
        let (mut conn, id) = with_gacha();
        let ids = candidates(&conn, id).unwrap();
        drawn(&conn, ids[1]);
        let (finished, added) = add_final(&mut conn, ids[1], 500).unwrap();
        assert!(added);
        assert_eq!(
            add_final(&mut conn, ids[1], 600).unwrap(),
            (finished, false)
        );
        let asked = job(&conn, finished).unwrap().unwrap();
        assert_eq!(
            (asked.kind, asked.state, asked.seed),
            (Kind::Final, State::Waiting, 8)
        );
        assert_eq!(asked.recipe, recipe(Family::Anima));
        let view = final_view(&conn, finished).unwrap().unwrap();
        assert_eq!(
            (view.gacha, view.candidate, view.seed, view.created),
            (Some(id), Some(ids[1]), 8, 500)
        );
        // one that failed or was cancelled is asked for anew
        assert!(start(&conn, finished, 700).unwrap());
        assert!(finish(&conn, finished, Err("interrupted".into()), 800).unwrap());
        let (again, added) = add_final(&mut conn, ids[1], 900).unwrap();
        assert!(added && again != finished);
    }

    #[test]
    fn a_candidate_tells_the_finished_picture_last_asked_from_it_and_where_it_stands() {
        let (mut conn, id) = with_gacha();
        let ids = candidates(&conn, id).unwrap();
        let marks = |conn: &Connection| -> Vec<Option<Mark>> {
            gacha(conn, id)
                .unwrap()
                .unwrap()
                .candidates
                .into_iter()
                .map(|c| c.finished_picture)
                .collect()
        };
        assert_eq!(marks(&conn), [None, None, None]);
        drawn(&conn, ids[1]);
        let (first, _) = add_final(&mut conn, ids[1], 500).unwrap();
        let mark = |id, state| Some(Mark { id, state });
        assert_eq!(marks(&conn), [None, mark(first, State::Waiting), None]);
        assert!(start(&conn, first, 600).unwrap());
        assert!(finish(&conn, first, Err("interrupted".into()), 700).unwrap());
        assert_eq!(marks(&conn), [None, mark(first, State::Failed), None]);
        let (again, _) = add_final(&mut conn, ids[1], 800).unwrap();
        assert_eq!(
            marks(&conn),
            [None, mark(again, State::Waiting), None],
            "the last asked for"
        );
        drawn(&conn, again);
        assert_eq!(marks(&conn)[1], mark(again, State::Done));
        let listed = &gachas(&conn, None, 10).unwrap()[0].candidates[1];
        assert_eq!(listed.finished_picture, mark(again, State::Done));
        let json = serde_json::to_value(listed).unwrap();
        assert_eq!(
            json["final"],
            serde_json::json!({"id": again, "state": "done"})
        );
        delete(&mut conn, &[again, first]).unwrap();
        assert_eq!(marks(&conn), [None, None, None]);
    }

    #[test]
    fn a_finished_picture_is_not_asked_from_what_is_no_drawn_candidate() {
        let (mut conn, id) = with_gacha();
        let ids = candidates(&conn, id).unwrap();
        assert!(matches!(
            add_final(&mut conn, ids[0], 1),
            Err(Refused::Conflict(_))
        ));
        assert!(matches!(
            add_final(&mut conn, 999, 1),
            Err(Refused::NotFound(_))
        ));
        drawn(&conn, ids[0]);
        let (finished, _) = add_final(&mut conn, ids[0], 1).unwrap();
        assert!(
            matches!(add_final(&mut conn, finished, 1), Err(Refused::NotFound(_))),
            "a finished picture is no candidate"
        );
    }

    #[test]
    fn the_finished_pictures_wait_with_the_drafts_and_say_what_they_draw() {
        let (mut conn, id) = with_gacha();
        let ids = candidates(&conn, id).unwrap();
        drawn(&conn, ids[0]);
        let (finished, _) = add_final(&mut conn, ids[0], 1).unwrap();
        let open = open_jobs(&conn).unwrap();
        assert!(open.contains(&Open {
            id: finished,
            kind: Kind::Final,
            state: State::Waiting
        }));
        assert_eq!(open.len(), 3);
        assert_eq!(
            kind(&conn, finished).unwrap(),
            Some((Kind::Final, State::Waiting))
        );
        assert_eq!(
            kind(&conn, ids[0]).unwrap(),
            Some((Kind::Draft, State::Done))
        );
        assert_eq!(kind(&conn, 999).unwrap(), None);
    }

    #[test]
    fn deleting_a_gacha_leaves_its_finished_pictures_and_their_recipe() {
        let (mut conn, id) = with_gacha();
        let ids = candidates(&conn, id).unwrap();
        drawn(&conn, ids[2]);
        let (finished, _) = add_final(&mut conn, ids[2], 1).unwrap();
        let deleted = delete(&mut conn, &ids).unwrap();
        assert_eq!(
            deleted,
            ids.iter().map(|id| (*id, Kind::Draft)).collect::<Vec<_>>()
        );
        assert_eq!(gacha(&conn, id).unwrap(), None);
        assert!(candidates(&conn, id).unwrap().is_empty());
        let view = final_view(&conn, finished).unwrap().unwrap();
        assert_eq!((view.gacha, view.candidate), (None, None));
        assert_eq!(view.recipe, Some(recipe(Family::Anima)));
        assert_eq!(
            delete(&mut conn, &[finished]).unwrap(),
            [(finished, Kind::Final)]
        );
        let orders: i64 = conn
            .query_row("SELECT count(*) FROM orders", [], |row| row.get(0))
            .unwrap();
        assert_eq!(orders, 0, "an order without jobs is gone");
        assert!(delete(&mut conn, &[finished]).unwrap().is_empty());
    }

    #[test]
    fn the_gachas_and_the_finished_pictures_are_listed_the_last_first() {
        let mut conn = db::memory();
        let gachas_made: Vec<i64> = (0..3)
            .map(|n| add_gacha(&mut conn, &recipe(Family::Anima), &[n], n.cast_signed()).unwrap())
            .collect();
        let listed = |before, limit| -> Vec<i64> {
            gachas(&conn, before, limit)
                .unwrap()
                .iter()
                .map(|g| g.id)
                .collect()
        };
        assert_eq!(
            listed(None, 10),
            [gachas_made[2], gachas_made[1], gachas_made[0]]
        );
        assert_eq!(listed(None, 2), [gachas_made[2], gachas_made[1]]);
        assert_eq!(listed(Some(gachas_made[1]), 10), [gachas_made[0]]);
        let mut finals_made = Vec::new();
        for gacha in &gachas_made {
            let candidate = candidates(&conn, *gacha).unwrap()[0];
            drawn(&conn, candidate);
            finals_made.push(add_final(&mut conn, candidate, 1).unwrap().0);
        }
        let listed: Vec<i64> = finals(&conn, None, 10, None)
            .unwrap()
            .iter()
            .map(|f| f.id)
            .collect();
        assert_eq!(listed, [finals_made[2], finals_made[1], finals_made[0]]);
        let listed: Vec<i64> = finals(&conn, Some(finals_made[2]), 1, None)
            .unwrap()
            .iter()
            .map(|f| f.id)
            .collect();
        assert_eq!(listed, [finals_made[1]]);
        assert_eq!(
            gachas(&conn, None, 10).unwrap().len(),
            3,
            "a finished one is no gacha"
        );
    }

    #[test]
    fn the_family_last_given_to_comfyui_is_that_of_the_job_last_started() {
        let mut conn = db::memory();
        assert_eq!(last_holds(&conn).unwrap(), None);
        let anima = add_gacha(&mut conn, &recipe(Family::Anima), &[1], 1).unwrap();
        let moss = add_gacha(&mut conn, &recipe(Family::MossImage), &[1], 2).unwrap();
        assert_eq!(last_holds(&conn).unwrap(), None, "none was started");
        assert!(start(&conn, candidates(&conn, moss).unwrap()[0], 10).unwrap());
        assert_eq!(
            last_holds(&conn).unwrap(),
            Some(Holds::Family(Family::MossImage))
        );
        let anima_candidate = candidates(&conn, anima).unwrap()[0];
        drawn(&conn, anima_candidate);
        assert_eq!(
            last_holds(&conn).unwrap(),
            Some(Holds::Family(Family::Anima))
        );
        // a tool's work after it
        let picture = add_final(&mut conn, anima_candidate, 20).unwrap().0;
        drawn(&conn, picture);
        let cut = add_edit(
            &mut conn,
            &tool_recipe(picture, Operation::Cutout),
            &[0],
            400,
        )
        .unwrap();
        let job = edit_view(&conn, cut).unwrap().unwrap().finals[0].id;
        assert!(start(&conn, job, 500).unwrap());
        assert_eq!(
            last_holds(&conn).unwrap(),
            Some(Holds::Tool(Operation::Cutout))
        );
    }

    /// The recipe of the work of a tool that does `operation` to `picture`.
    fn tool_recipe(picture: i64, operation: Operation) -> Recipe {
        Recipe {
            model: "ben3".into(),
            family: None,
            positive: String::new(),
            negative: String::new(),
            sent: Prompts {
                positive: String::new(),
                negative: String::new(),
            },
            loras: Vec::new(),
            settings: Settings {
                width: 1664,
                height: 2432,
                steps: 0,
                cfg: 0.0,
                sampler: String::new(),
                scheduler: String::new(),
            },
            gacha: None,
            inputs: vec![picture],
            strength: None,
            masked: None,
            tool: Some(operation),
            tool_options: crate::orders::ToolOptions::default(),
            edit_options: crate::orders::EditOptions::default(),
            controlnets: Vec::new(),
        }
    }

    #[test]
    fn the_work_of_a_tool_is_an_edit_of_its_picture_that_says_what_it_did_and_no_prompt() {
        let mut conn = db::memory();
        let gacha = add_gacha(&mut conn, &recipe(Family::Anima), &[1], 1).unwrap();
        let candidate = candidates(&conn, gacha).unwrap()[0];
        drawn(&conn, candidate);
        let picture = add_final(&mut conn, candidate, 2).unwrap().0;
        drawn(&conn, picture);
        let asked = tool_recipe(picture, Operation::Upscale);
        let id = add_edit(&mut conn, &asked, &[0], 3).unwrap();
        let view = edit_view(&conn, id).unwrap().unwrap();
        assert_eq!(view.recipe, asked);
        let made = &view.finals[0];
        assert_eq!(
            (made.kind, made.width, made.height),
            (Made::Edit, 1664, 2432)
        );
        assert_eq!(
            serde_json::to_value(&view.recipe).unwrap()["tool"],
            "upscale"
        );
        // the history holds the prompts asked for, and a tool is asked for none
        let entries: i64 = conn
            .query_row("SELECT count(*) FROM prompt_history", [], |row| row.get(0))
            .unwrap();
        assert_eq!(entries, 1, "the gacha's alone");
        // its picture is taken until it is made
        assert!(holders(&conn, picture).unwrap().is_empty());
        assert_eq!(needed(&conn, picture).unwrap(), Some(id));

        // custom tool_options persist and round-trip cleanly via edit_view and job
        let mut custom = tool_recipe(picture, Operation::Upscale);
        custom.tool_options = crate::orders::ToolOptions {
            background: None,
            scale: Some(4),
            creativity: Some(6),
        };
        let custom_id = add_edit(&mut conn, &custom, &[0], 4).unwrap();
        let custom_view = edit_view(&conn, custom_id).unwrap().unwrap();
        assert_eq!(custom_view.recipe.tool_options, custom.tool_options);
        let custom_job = job(&conn, custom_view.finals[0].id).unwrap().unwrap();
        assert_eq!(custom_job.recipe.tool_options, custom.tool_options);
    }

    #[test]
    fn an_order_is_open_while_a_job_of_it_is_still_to_be_drawn() {
        let mut conn = db::memory();
        let gacha = add_gacha(&mut conn, &recipe(Family::Anima), &[1, 2], 1).unwrap();
        let ids = candidates(&conn, gacha).unwrap();
        assert!(order_open(&conn, gacha).unwrap());
        drawn(&conn, ids[0]);
        assert!(order_open(&conn, gacha).unwrap(), "the second waits");
        drawn(&conn, ids[1]);
        assert!(!order_open(&conn, gacha).unwrap());
        assert!(!order_open(&conn, 999).unwrap(), "no such order");
    }

    #[test]
    fn a_finished_picture_tells_whether_it_is_in_the_album_its_labels_and_where_it_is() {
        let mut conn = db::memory();
        let id = import(&mut conn, "sea.png", (64, 48), 1).unwrap();
        let plain = final_view(&conn, id).unwrap().unwrap();
        assert_eq!(
            (plain.album, plain.added, plain.labels.len()),
            (false, None, 0)
        );
        assert_eq!(
            (plain.picture.as_str(), plain.small.as_str()),
            (
                format!("/api/finals/{id}/picture").as_str(),
                format!("/api/finals/{id}/small").as_str()
            )
        );
        let named = |name: &str| {
            crate::album::named(&crate::album::Given {
                name: name.into(),
                reading: None,
            })
            .unwrap()
        };
        let sky = crate::album::keep(&conn, None, &named("sky"), 2)
            .unwrap()
            .id;
        let sea = crate::album::keep(&conn, None, &named("sea"), 3)
            .unwrap()
            .id;
        crate::album::put_label(&conn, id, sky, 10).unwrap();
        crate::album::put_label(&conn, id, sea, 11).unwrap();
        let kept = final_view(&conn, id).unwrap().unwrap();
        assert_eq!((kept.album, kept.added), (true, Some(10)));
        let tags: Vec<(i64, &str)> = kept
            .labels
            .iter()
            .map(|tag| (tag.id, tag.name.as_str()))
            .collect();
        assert_eq!(tags, [(sea, "sea"), (sky, "sky")], "by their names");
        // the shelf tells it in the one reading of the list
        let listed = finals(&conn, None, 10, None).unwrap();
        assert_eq!(listed[0], kept);
    }

    #[test]
    fn the_holds_are_kept_whole_in_their_order() {
        let conn = db::memory();
        assert_eq!(holds(&conn).unwrap(), crate::hold::Holds::default());
        let hold = |by: &str, until| crate::hold::Hold {
            by: by.into(),
            reason: format!("{by} の書き出し"),
            since_unix: 1_800_000_000,
            until_unix: until,
        };
        let kept = crate::hold::Holds::of(vec![hold("b", None), hold("a", Some(1_800_000_600))]);
        keep_holds(&conn, &kept).unwrap();
        assert_eq!(holds(&conn).unwrap(), kept);
        let fewer = crate::hold::Holds::of(vec![hold("a", None)]);
        keep_holds(&conn, &fewer).unwrap();
        assert_eq!(holds(&conn).unwrap(), fewer, "in the place of those before");
    }

    #[test]
    fn each_database_is_told_apart_and_keeps_its_number() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first.sqlite3");
        let number = instance(&db::open(&first).unwrap()).unwrap();
        assert_eq!(instance(&db::open(&first).unwrap()).unwrap(), number);
        let other = instance(&db::open(&dir.path().join("other.sqlite3")).unwrap()).unwrap();
        assert_ne!(other, number);
    }
}
