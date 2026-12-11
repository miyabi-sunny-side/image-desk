//! The user's flows: templates in their order, kept under a name, and their runs. A run begins
//! from a picture of the shelf and has each step make its edit of the picture the step before
//! made, one after another; every picture made stays on the shelf. The recipes of all its steps
//! are written when it is asked for, so that a template changed meanwhile changes no run; a
//! step's first input is filled in once the step before has made it. A run is in the database
//! whole, so the desk takes it up again after a restart, and it stops at the first step that
//! makes no picture (failed or cancelled). How each step ended is kept as it ended: a picture
//! deleted from the shelf since changes no record, and is told deleted.
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::orders::Recipe;
use crate::queue::State;
use crate::store::{self, Refused};
use crate::templates;

type Result<T> = std::result::Result<T, Refused>;

/// The most steps a flow has.
pub const STEPS_MOST: usize = 10;

/// A flow, as it is kept and told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Flow {
    pub id: i64,
    pub name: String,
    pub reading: Option<String>,
    /// Its templates, in their order.
    pub steps: Vec<FlowStep>,
    /// When it was made and changed last: Unix time in milliseconds.
    pub created: i64,
    pub updated: i64,
}

/// A step of a flow: a template, by its id and its name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FlowStep {
    pub template: i64,
    pub name: String,
}

/// A flow as the user gives it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Given {
    pub name: String,
    #[serde(default)]
    pub reading: Option<String>,
    /// The ids of its templates, in their order.
    pub steps: Vec<i64>,
}

/// A step of a run as it was asked for: its template and the template's name then, the recipe
/// of its edit (whose first input the step before fills in) and the seeds of its pictures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Planned {
    pub template: i64,
    pub name: String,
    pub recipe: Recipe,
    pub seeds: Vec<u64>,
}

/// Where a run stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Running,
    Done,
    Failed,
    Cancelled,
}

/// Where a step of a run stands: not begun, or as its pictures stand, or how it ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StepState {
    /// The step before has not made its picture yet.
    Pending,
    /// The run stopped before it: it was never asked for.
    Skipped,
    Waiting,
    Running,
    Done,
    Failed,
    Cancelled,
}

/// A run of a flow, as it is told.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Run {
    pub id: i64,
    /// The flow it is a run of, while the flow is there.
    pub flow: Option<i64>,
    /// The name of the flow when it was run.
    pub name: String,
    /// The picture of the shelf it began from, and whether it was deleted from the shelf since.
    pub picture: i64,
    pub picture_deleted: bool,
    pub state: RunState,
    /// Why it failed: which step, and what that step was told.
    pub error: Option<String>,
    pub steps: Vec<RunStep>,
    pub created: i64,
    pub updated: i64,
}

/// A step of a run, as it is told.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunStep {
    pub template: i64,
    pub name: String,
    /// `edit`, `upscale` or `cutout`.
    pub does: &'static str,
    /// The model or the tool it is made by.
    pub model: String,
    /// The edit it made, once it began.
    pub edit: Option<i64>,
    /// The picture it handed on, once it made it, and whether it was deleted from the shelf
    /// since.
    pub picture: Option<i64>,
    pub picture_deleted: bool,
    pub state: StepState,
}

/// `given` as a flow is kept: its name named, and its steps.
///
/// # Errors
///
/// Tells what of `given` will not do.
pub fn checked(given: &Given) -> std::result::Result<(crate::tags::sets::Named, Vec<i64>), String> {
    let named = templates::named(&given.name, given.reading.as_deref())?;
    if given.steps.is_empty() || given.steps.len() > STEPS_MOST {
        return Err(format!(
            "steps: a flow is of 1 to {STEPS_MOST} templates, not {}",
            given.steps.len()
        ));
    }
    Ok((named, given.steps.clone()))
}

/// The columns of a flow, as [`flow`] reads them.
const COLUMNS: &str = "id, name, reading, created, updated, \
     (SELECT json_group_array(json_array(s.template_id, t.name)) FROM \
      (SELECT template_id FROM flow_steps WHERE flow_id = flows.id ORDER BY position) s \
      JOIN templates t ON t.id = s.template_id) AS steps";

fn flow(row: &Row) -> rusqlite::Result<Flow> {
    let steps: String = row.get("steps")?;
    let steps: Vec<(i64, String)> = serde_json::from_str(&steps).unwrap_or_default();
    Ok(Flow {
        id: row.get("id")?,
        name: row.get("name")?,
        reading: row.get("reading")?,
        steps: steps
            .into_iter()
            .map(|(template, name)| FlowStep { template, name })
            .collect(),
        created: row.get("created")?,
        updated: row.get("updated")?,
    })
}

/// The flows, the last changed first.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn list(conn: &Connection) -> Result<Vec<Flow>> {
    let flows = conn
        .prepare(&format!(
            "SELECT {COLUMNS} FROM flows ORDER BY updated DESC, id DESC"
        ))?
        .query_map([], flow)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(flows)
}

/// Flow `id`, if it is there.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn get(conn: &Connection, id: i64) -> Result<Option<Flow>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM flows WHERE id = ?1"),
            [id],
            flow,
        )
        .optional()?)
}

/// Keeps the flow `named` of the templates `steps` as flow `id` (a new one when there is none),
/// at `now`.
///
/// # Errors
///
/// [`Refused::Conflict`] when another flow has the name, [`Refused::NotFound`] when there is
/// no such flow or template, and [`Refused::Failed`] when the database fails.
pub fn keep(
    conn: &Connection,
    id: Option<i64>,
    named: &crate::tags::sets::Named,
    steps: &[i64],
    now: i64,
) -> Result<Flow> {
    let other: Option<i64> = conn
        .query_row(
            "SELECT id FROM flows WHERE folded = ?1",
            [&named.folded],
            |row| row.get(0),
        )
        .optional()?;
    if other.is_some_and(|other| Some(other) != id) {
        return Err(Refused::Conflict(format!(
            "name: another flow is named {}",
            named.name
        )));
    }
    for template in steps {
        if templates::get(conn, *template)?.is_none() {
            return Err(Refused::NotFound(format!(
                "steps: there is no template {template}"
            )));
        }
    }
    let tx = conn.unchecked_transaction()?;
    let id = if let Some(id) = id {
        let changed = tx.execute(
            "UPDATE flows SET name = ?2, folded = ?3, reading = ?4, updated = ?5 WHERE id = ?1",
            params![id, named.name, named.folded, named.reading, now],
        )?;
        if changed == 0 {
            return Err(Refused::NotFound(format!("there is no flow {id}")));
        }
        tx.execute("DELETE FROM flow_steps WHERE flow_id = ?1", [id])?;
        id
    } else {
        tx.execute(
            "INSERT INTO flows (name, folded, reading, created, updated) \
             VALUES (?1, ?2, ?3, ?4, ?4)",
            params![named.name, named.folded, named.reading, now],
        )?;
        tx.last_insert_rowid()
    };
    {
        let mut add = tx.prepare(
            "INSERT INTO flow_steps (flow_id, position, template_id) VALUES (?1, ?2, ?3)",
        )?;
        for (position, template) in steps.iter().enumerate() {
            add.execute(params![
                id,
                i64::try_from(position).unwrap_or(i64::MAX),
                template
            ])?;
        }
    }
    tx.commit()?;
    get(conn, id)?.ok_or_else(|| Refused::Failed(format!("flow {id} is gone")))
}

/// Deletes flow `id`. Its runs stay.
///
/// # Errors
///
/// [`Refused::NotFound`] when there is none, and [`Refused::Failed`] when the database fails.
pub fn delete(conn: &Connection, id: i64) -> Result<()> {
    if conn.execute("DELETE FROM flows WHERE id = ?1", [id])? == 0 {
        return Err(Refused::NotFound(format!("there is no flow {id}")));
    }
    Ok(())
}

/// Begins a run of flow `flow` (by its name `name` then) of the steps `planned` from picture
/// `picture` at `now`, the first step's edit asked for with it, and answers with its id. The
/// first step's recipe takes the picture as its first input.
///
/// # Errors
///
/// As [`store::add_edit`]: when the picture or a reference is no finished picture drawn.
pub fn start(
    conn: &mut Connection,
    flow: Option<i64>,
    name: &str,
    picture: i64,
    planned: &[Planned],
    now: i64,
) -> Result<i64> {
    let first = planned
        .first()
        .ok_or_else(|| Refused::Failed("a run of no step".into()))?;
    let steps =
        serde_json::to_string(planned).map_err(|error| Refused::Failed(error.to_string()))?;
    let tx = conn.transaction()?;
    let order = store::add_made_in(&tx, &first.recipe, None, &first.seeds, now)?;
    tx.execute(
        "INSERT INTO flow_runs (flow_id, name, picture, steps, state, created, updated) \
         VALUES (?1, ?2, ?3, ?4, 'running', ?5, ?5)",
        params![flow, name, picture, steps, now],
    )?;
    let run = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO flow_run_steps (run_id, position, order_id) VALUES (?1, 0, ?2)",
        params![run, order],
    )?;
    tx.commit()?;
    Ok(run)
}

/// The finished pictures of `order`: each its id, state and error, in the order of its seeds.
fn made(conn: &Connection, order: i64) -> Result<Vec<(i64, State, Option<String>)>> {
    let made = conn
        .prepare_cached(
            "SELECT id, state, error FROM jobs WHERE order_id = ?1 AND kind = 'final' \
             ORDER BY id",
        )?
        .query_map([order], |row| {
            let state: String = row.get("state")?;
            let state = match state.as_str() {
                "waiting" => State::Waiting,
                "running" => State::Running,
                "done" => State::Done,
                "failed" => State::Failed,
                _ => State::Cancelled,
            };
            Ok((row.get("id")?, state, row.get("error")?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(made)
}

/// What comes of a step whose pictures are `made`: nothing yet while one is still to be drawn;
/// the first picture drawn, which goes on; or, when none was, that it was cancelled, or why it
/// failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Going,
    Made(i64),
    Cancelled,
    Failed(String),
}

/// What comes of a step whose pictures are `made`, as [`Outcome`] tells.
#[must_use]
pub fn outcome(made: &[(i64, State, Option<String>)]) -> Outcome {
    if made.iter().any(|(_, state, _)| state.open()) {
        return Outcome::Going;
    }
    if let Some((id, _, _)) = made.iter().find(|(_, state, _)| *state == State::Done) {
        return Outcome::Made(*id);
    }
    if made.iter().any(|(_, state, _)| *state == State::Cancelled) {
        return Outcome::Cancelled;
    }
    Outcome::Failed(
        made.iter()
            .find_map(|(_, _, error)| error.clone())
            .unwrap_or_else(|| "it made no picture".to_owned()),
    )
}

/// Takes every run on whose step has ended: the next step is asked for with the picture it
/// made, or the run is done, failed or cancelled. Answers whether any run changed.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn advance(conn: &mut Connection, now: i64) -> Result<bool> {
    let running: Vec<(i64, String)> = conn
        .prepare("SELECT id, steps FROM flow_runs WHERE state = 'running' ORDER BY id")?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut changed = false;
    for (run, steps) in running {
        let planned: Vec<Planned> = serde_json::from_str(&steps).unwrap_or_default();
        let tx = conn.transaction()?;
        let current: Option<(i64, Option<i64>)> = tx
            .query_row(
                "SELECT position, order_id FROM flow_run_steps WHERE run_id = ?1 \
                 ORDER BY position DESC LIMIT 1",
                [run],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let (at, order) = current.unwrap_or((0, None));
        let index = usize::try_from(at).unwrap_or(0);
        let named = |why: &str| {
            let name = planned.get(index).map_or("", |step| step.name.as_str());
            format!("step {} ({name}): {why}", index + 1)
        };
        let outcome = match order {
            Some(order) => outcome(&made(&tx, order)?),
            None => Outcome::Failed("its edit is gone".to_owned()),
        };
        let ended = |state: RunState, error: Option<String>| -> Result<()> {
            let word = match state {
                RunState::Running => "running",
                RunState::Done => "done",
                RunState::Failed => "failed",
                RunState::Cancelled => "cancelled",
            };
            tx.execute(
                "UPDATE flow_runs SET state = ?2, error = ?3, updated = ?4 WHERE id = ?1",
                params![run, word, error, now],
            )?;
            Ok(())
        };
        // how the step ended, kept as it ended
        let step_ended = |word: &str, picture: Option<i64>| -> Result<()> {
            tx.execute(
                "UPDATE flow_run_steps SET state = ?3, picture = ?4 \
                 WHERE run_id = ?1 AND position = ?2",
                params![run, at, word, picture],
            )?;
            Ok(())
        };
        match outcome {
            Outcome::Going => continue,
            Outcome::Cancelled => {
                step_ended("cancelled", None)?;
                ended(RunState::Cancelled, None)?;
            }
            Outcome::Failed(why) => {
                step_ended("failed", None)?;
                ended(RunState::Failed, Some(named(&why)))?;
            }
            Outcome::Made(picture) => {
                step_ended("done", Some(picture))?;
                match planned.get(index + 1) {
                    None => ended(RunState::Done, None)?,
                    Some(next) => {
                        let mut recipe = next.recipe.clone();
                        if let Some(first) = recipe.inputs.first_mut() {
                            *first = picture;
                        }
                        match store::add_made_in(&tx, &recipe, None, &next.seeds, now) {
                            Ok(order) => {
                                tx.execute(
                                    "INSERT INTO flow_run_steps (run_id, position, order_id) \
                                     VALUES (?1, ?2, ?3)",
                                    params![run, at + 1, order],
                                )?;
                                tx.execute(
                                    "UPDATE flow_runs SET updated = ?2 WHERE id = ?1",
                                    params![run, now],
                                )?;
                            }
                            Err(Refused::NotFound(why) | Refused::Conflict(why)) => {
                                let name = next.name.as_str();
                                ended(
                                    RunState::Failed,
                                    Some(format!("step {} ({name}): {why}", index + 2)),
                                )?;
                            }
                            Err(failed @ Refused::Failed(_)) => return Err(failed),
                        }
                    }
                }
            }
        }
        tx.commit()?;
        changed = true;
    }
    Ok(changed)
}

/// The finished pictures still to be drawn of the step run `id` is at, which cancelling it
/// cancels, once it is marked cancelled; none when it is not running.
///
/// # Errors
///
/// [`Refused::NotFound`] when there is no such run, and [`Refused::Failed`] when the database
/// fails.
pub fn cancel(conn: &mut Connection, id: i64, now: i64) -> Result<Vec<i64>> {
    let tx = conn.transaction()?;
    let state: Option<String> = tx
        .query_row("SELECT state FROM flow_runs WHERE id = ?1", [id], |row| {
            row.get(0)
        })
        .optional()?;
    match state.as_deref() {
        None => return Err(Refused::NotFound(format!("there is no run {id}"))),
        Some("running") => {}
        Some(_) => return Ok(Vec::new()),
    }
    let open: Vec<i64> = tx
        .prepare(
            "SELECT j.id FROM flow_run_steps s JOIN jobs j ON j.order_id = s.order_id \
             WHERE s.run_id = ?1 AND j.state IN ('waiting', 'running') ORDER BY j.id",
        )?
        .query_map([id], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let cancelled = store::cancel(&tx, &open, now)?;
    // the step it is at, which made no picture yet
    tx.execute(
        "UPDATE flow_run_steps SET state = 'cancelled' WHERE run_id = ?1 AND state IS NULL",
        [id],
    )?;
    tx.execute(
        "UPDATE flow_runs SET state = 'cancelled', updated = ?2 WHERE id = ?1",
        params![id, now],
    )?;
    tx.commit()?;
    Ok(cancelled)
}

/// What a step of `recipe` does, and by which model or tool.
fn does(recipe: &Recipe) -> &'static str {
    recipe.tool.map_or("edit", crate::orders::operation_word)
}

/// Where the step whose pictures are `made` stands.
fn standing(made: &[(i64, State, Option<String>)]) -> StepState {
    let any = |wanted: State| made.iter().any(|(_, state, _)| *state == wanted);
    if any(State::Running) {
        StepState::Running
    } else if any(State::Waiting) {
        StepState::Waiting
    } else if any(State::Done) {
        StepState::Done
    } else if any(State::Cancelled) {
        StepState::Cancelled
    } else {
        StepState::Failed
    }
}

/// A step of a run that was asked for, as the database keeps it.
struct Begun {
    position: i64,
    edit: Option<i64>,
    picture: Option<i64>,
    /// How it ended, once it did.
    ended: Option<String>,
    /// Whether its picture was deleted from the shelf since.
    deleted: bool,
}

fn run(conn: &Connection, row: &Row) -> Result<Run> {
    let id: i64 = row.get("id")?;
    let steps: String = row.get("steps")?;
    let planned: Vec<Planned> = serde_json::from_str(&steps).unwrap_or_default();
    let state = match row.get::<_, String>("state")?.as_str() {
        "done" => RunState::Done,
        "failed" => RunState::Failed,
        "cancelled" => RunState::Cancelled,
        _ => RunState::Running,
    };
    let begun: Vec<Begun> = conn
        .prepare_cached(
            "SELECT position, order_id, picture, state, picture IS NOT NULL AND NOT EXISTS \
             (SELECT 1 FROM jobs WHERE id = flow_run_steps.picture) AS deleted \
             FROM flow_run_steps WHERE run_id = ?1 ORDER BY position",
        )?
        .query_map([id], |row| {
            Ok(Begun {
                position: row.get(0)?,
                edit: row.get(1)?,
                picture: row.get(2)?,
                ended: row.get(3)?,
                deleted: row.get(4)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut steps = Vec::with_capacity(planned.len());
    for (at, step) in planned.iter().enumerate() {
        let begun = begun
            .iter()
            .find(|begun| usize::try_from(begun.position).ok() == Some(at));
        let state = match begun {
            None if state == RunState::Running => StepState::Pending,
            None => StepState::Skipped,
            Some(Begun {
                ended: Some(ended), ..
            }) => match ended.as_str() {
                "done" => StepState::Done,
                "cancelled" => StepState::Cancelled,
                _ => StepState::Failed,
            },
            Some(Begun {
                edit: Some(order), ..
            }) => standing(&made(conn, *order)?),
            Some(_) => StepState::Failed,
        };
        steps.push(RunStep {
            template: step.template,
            name: step.name.clone(),
            does: does(&step.recipe),
            model: step.recipe.model.clone(),
            edit: begun.and_then(|begun| begun.edit),
            picture: begun.and_then(|begun| begun.picture),
            picture_deleted: begun.is_some_and(|begun| begun.deleted),
            state,
        });
    }
    Ok(Run {
        id,
        flow: row.get("flow_id")?,
        name: row.get("name")?,
        picture: row.get("picture")?,
        picture_deleted: row.get("picture_deleted")?,
        state,
        error: row.get("error")?,
        steps,
        created: row.get("created")?,
        updated: row.get("updated")?,
    })
}

/// Run `id`, if it is there.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn run_view(conn: &Connection, id: i64) -> Result<Option<Run>> {
    let mut found = conn.prepare(
        "SELECT id, flow_id, name, picture, steps, state, error, created, updated, \
         NOT EXISTS (SELECT 1 FROM jobs WHERE id = flow_runs.picture) AS picture_deleted \
         FROM flow_runs WHERE id = ?1",
    )?;
    let mut rows = found.query([id])?;
    match rows.next()? {
        Some(row) => Ok(Some(run(conn, row)?)),
        None => Ok(None),
    }
}

/// The runs before `before` (or all), the last first, at most `limit`.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn runs(conn: &Connection, before: Option<i64>, limit: u32) -> Result<Vec<Run>> {
    let mut found = conn.prepare(
        "SELECT id, flow_id, name, picture, steps, state, error, created, updated, \
         NOT EXISTS (SELECT 1 FROM jobs WHERE id = flow_runs.picture) AS picture_deleted \
         FROM flow_runs WHERE ?1 IS NULL OR id < ?1 ORDER BY id DESC LIMIT ?2",
    )?;
    let mut rows = found.query(params![before, limit])?;
    let mut all = Vec::new();
    while let Some(row) = rows.next()? {
        all.push(run(conn, row)?);
    }
    Ok(all)
}

/// Lets the record of run `id` go, which has ended. The pictures it made stay on the shelf.
///
/// # Errors
///
/// [`Refused::NotFound`] when there is no such run, [`Refused::Conflict`] while it goes (cancel
/// it first), and [`Refused::Failed`] when the database fails.
pub fn forget(conn: &Connection, id: i64) -> Result<()> {
    let state: Option<String> = conn
        .query_row("SELECT state FROM flow_runs WHERE id = ?1", [id], |row| {
            row.get(0)
        })
        .optional()?;
    match state.as_deref() {
        None => Err(Refused::NotFound(format!("there is no run {id}"))),
        Some("running") => Err(Refused::Conflict(format!(
            "run {id} is still going: cancel it first"
        ))),
        Some(_) => {
            conn.execute("DELETE FROM flow_runs WHERE id = ?1", [id])?;
            Ok(())
        }
    }
}

/// The runs still going that take finished picture `picture` in a step not begun yet.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn holding(conn: &Connection, picture: i64) -> Result<Vec<i64>> {
    let running: Vec<(i64, String, i64)> = conn
        .prepare_cached(
            "SELECT r.id, r.steps, (SELECT max(position) FROM flow_run_steps \
             WHERE run_id = r.id) FROM flow_runs r WHERE r.state = 'running'",
        )?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(running
        .into_iter()
        .filter(|(_, steps, at)| {
            let planned: Vec<Planned> = serde_json::from_str(steps).unwrap_or_default();
            planned
                .iter()
                .skip(usize::try_from(*at + 1).unwrap_or(0))
                .any(|step| step.recipe.inputs.iter().skip(1).any(|id| *id == picture))
        })
        .map(|(id, _, _)| id)
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::orders::Prompts;
    use image_desk_catalog::{Family, Operation, Settings};

    /// The recipe of an edit of `inputs` by a model that edits, or of a tool's work on one.
    fn recipe(inputs: Vec<i64>, tool: Option<Operation>) -> Recipe {
        Recipe {
            model: if tool.is_some() { "ben3" } else { "editor" }.into(),
            family: tool.is_none().then_some(Family::PH3Image),
            positive: "make <Picture 1> a night scene".into(),
            negative: String::new(),
            sent: Prompts {
                positive: "make <Picture 1> a night scene".into(),
                negative: String::new(),
            },
            loras: Vec::new(),
            settings: Settings {
                width: 64,
                height: 48,
                steps: 2,
                cfg: 1.0,
                sampler: "euler".into(),
                scheduler: "simple".into(),
            },
            gacha: None,
            inputs,
            strength: None,
            masked: None,
            tool,
            tool_options: crate::orders::ToolOptions::default(),
            edit_options: crate::orders::EditOptions::default(),
            controlnets: Vec::new(),
        }
    }

    fn step(name: &str, recipe: Recipe) -> Planned {
        Planned {
            template: 1,
            name: name.into(),
            recipe,
            seeds: vec![7],
        }
    }

    fn picture(conn: &mut Connection) -> i64 {
        store::import(conn, "sea.png", (64, 48), 1).unwrap()
    }

    /// The finished pictures of the step run `run` is at, drawn as `state` tells, with `error`.
    fn ended(conn: &Connection, run: i64, state: &str, error: Option<&str>) {
        let changed = conn
            .execute(
                "UPDATE jobs SET state = ?2, error = ?3, finished = 9 WHERE order_id = \
                 (SELECT order_id FROM flow_run_steps WHERE run_id = ?1 ORDER BY position DESC \
                 LIMIT 1)",
                params![run, state, error],
            )
            .unwrap();
        assert!(changed > 0, "the step has pictures");
    }

    #[test]
    fn a_step_goes_on_with_its_first_picture_drawn_and_else_tells_how_it_ended() {
        let made = |states: &[(i64, State, Option<&str>)]| {
            outcome(
                &states
                    .iter()
                    .map(|(id, state, error)| (*id, *state, error.map(str::to_owned)))
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(
            made(&[(1, State::Done, None), (2, State::Running, None)]),
            Outcome::Going
        );
        assert_eq!(
            made(&[
                (1, State::Failed, Some("x")),
                (2, State::Done, None),
                (3, State::Done, None)
            ]),
            Outcome::Made(2)
        );
        assert_eq!(
            made(&[(1, State::Cancelled, None), (2, State::Failed, Some("x"))]),
            Outcome::Cancelled
        );
        assert_eq!(
            made(&[(1, State::Failed, Some("CUDA out of memory"))]),
            Outcome::Failed("CUDA out of memory".into())
        );
    }

    #[test]
    fn a_run_has_each_step_edit_what_the_step_before_made_until_it_is_done() {
        let mut conn = db::memory();
        let (start_from, reference) = (picture(&mut conn), picture(&mut conn));
        let planned = [
            step("night", recipe(vec![start_from, reference], None)),
            step("cut", recipe(vec![0], Some(Operation::Cutout))),
        ];
        let id = start(&mut conn, None, "night and cut", start_from, &planned, 10).unwrap();
        let begun = run_view(&conn, id).unwrap().unwrap();
        assert_eq!(
            (begun.state, begun.name.as_str(), begun.picture),
            (RunState::Running, "night and cut", start_from)
        );
        let states: Vec<StepState> = begun.steps.iter().map(|step| step.state).collect();
        assert_eq!(states, [StepState::Waiting, StepState::Pending]);
        assert_eq!(
            (begun.steps[0].does, begun.steps[1].does),
            ("edit", "cutout")
        );
        assert!(!advance(&mut conn, 11).unwrap(), "nothing ended yet");

        ended(&conn, id, "done", None);
        assert!(advance(&mut conn, 12).unwrap());
        let going = run_view(&conn, id).unwrap().unwrap();
        let first = going.steps[0]
            .picture
            .expect("the first step made its picture");
        assert_eq!(going.steps[1].state, StepState::Waiting);
        let second = going.steps[1].edit.expect("the second step began");
        let view = store::edit_view(&conn, second).unwrap().unwrap();
        assert_eq!(view.recipe.inputs, [first], "of what the step before made");
        assert_eq!(view.recipe.tool, Some(Operation::Cutout));
        // a reference a later step takes is held while the run goes
        assert!(
            holding(&conn, reference).unwrap().is_empty(),
            "the first step took it already"
        );

        ended(&conn, id, "done", None);
        assert!(advance(&mut conn, 13).unwrap());
        let done = run_view(&conn, id).unwrap().unwrap();
        assert_eq!((done.state, done.error), (RunState::Done, None));
        assert!(
            done.steps
                .iter()
                .all(|step| step.picture.is_some() && step.state == StepState::Done)
        );
        assert!(!advance(&mut conn, 14).unwrap(), "a run done is left");
    }

    #[test]
    fn a_run_stops_at_the_step_that_failed_or_was_cancelled_and_says_which() {
        let mut conn = db::memory();
        let start_from = picture(&mut conn);
        let planned = [
            step("night", recipe(vec![start_from], None)),
            step("cut", recipe(vec![0], Some(Operation::Cutout))),
        ];
        let failing = start(&mut conn, None, "two", start_from, &planned, 10).unwrap();
        ended(&conn, failing, "done", None);
        advance(&mut conn, 11).unwrap();
        ended(&conn, failing, "failed", Some("CUDA out of memory"));
        advance(&mut conn, 12).unwrap();
        let failed = run_view(&conn, failing).unwrap().unwrap();
        assert_eq!(failed.state, RunState::Failed);
        assert_eq!(
            failed.error.as_deref(),
            Some("step 2 (cut): CUDA out of memory")
        );
        assert_eq!(
            failed
                .steps
                .iter()
                .map(|step| step.state)
                .collect::<Vec<_>>(),
            [StepState::Done, StepState::Failed]
        );

        let cancelling = start(&mut conn, None, "two", start_from, &planned, 20).unwrap();
        let cancelled = cancel(&mut conn, cancelling, 21).unwrap();
        assert_eq!(cancelled.len(), 1, "the picture of the first step");
        let view = run_view(&conn, cancelling).unwrap().unwrap();
        assert_eq!(
            (view.state, view.steps[0].state, view.steps[1].state),
            (
                RunState::Cancelled,
                StepState::Cancelled,
                StepState::Skipped
            )
        );
        assert!(
            cancel(&mut conn, cancelling, 22).unwrap().is_empty(),
            "once"
        );
        assert!(matches!(
            cancel(&mut conn, 999, 23),
            Err(Refused::NotFound(_))
        ));
        // one whose picture was cancelled elsewhere stops so as well
        let elsewhere = start(&mut conn, None, "two", start_from, &planned, 30).unwrap();
        ended(&conn, elsewhere, "cancelled", None);
        advance(&mut conn, 31).unwrap();
        assert_eq!(
            run_view(&conn, elsewhere).unwrap().unwrap().state,
            RunState::Cancelled
        );
        let listed: Vec<i64> = runs(&conn, None, 10)
            .unwrap()
            .iter()
            .map(|run| run.id)
            .collect();
        assert_eq!(listed, [elsewhere, cancelling, failing], "the last first");
        assert_eq!(runs(&conn, Some(elsewhere), 1).unwrap()[0].id, cancelling);
    }

    #[test]
    fn a_run_that_ended_keeps_how_each_step_ended_though_its_pictures_are_deleted() {
        let mut conn = db::memory();
        let start_from = picture(&mut conn);
        let planned = [
            step("night", recipe(vec![start_from], None)),
            step("cut", recipe(vec![0], Some(Operation::Cutout))),
        ];
        let id = start(&mut conn, None, "two", start_from, &planned, 10).unwrap();
        for at in [11, 12] {
            ended(&conn, id, "done", None);
            advance(&mut conn, at).unwrap();
        }
        let done = run_view(&conn, id).unwrap().unwrap();
        assert_eq!(done.state, RunState::Done);
        let made: Vec<i64> = done.steps.iter().filter_map(|step| step.picture).collect();
        assert!(done.steps.iter().all(|step| !step.picture_deleted));
        // the pictures it made, and the one it began from, are deleted from the shelf
        let mut all = made.clone();
        all.push(start_from);
        store::delete(&mut conn, &all).unwrap();
        let after = run_view(&conn, id).unwrap().unwrap();
        assert_eq!((after.state, after.picture_deleted), (RunState::Done, true));
        let states: Vec<StepState> = after.steps.iter().map(|step| step.state).collect();
        assert_eq!(states, [StepState::Done, StepState::Done], "as they ended");
        let pictures: Vec<i64> = after.steps.iter().filter_map(|step| step.picture).collect();
        assert_eq!(pictures, made, "the pictures they made, by their ids");
        assert!(after.steps.iter().all(|step| step.picture_deleted));
        assert!(!advance(&mut conn, 13).unwrap(), "nothing changes it");
    }

    #[test]
    fn the_steps_a_run_that_stopped_never_asked_for_are_told_so() {
        let mut conn = db::memory();
        let start_from = picture(&mut conn);
        let planned = [
            step("night", recipe(vec![start_from], None)),
            step("cut", recipe(vec![0], Some(Operation::Cutout))),
            step("again", recipe(vec![0], None)),
        ];
        let cancelling = start(&mut conn, None, "three", start_from, &planned, 10).unwrap();
        let going = run_view(&conn, cancelling).unwrap().unwrap();
        assert_eq!(going.steps[2].state, StepState::Pending, "while it goes");
        cancel(&mut conn, cancelling, 11).unwrap();
        let cancelled = run_view(&conn, cancelling).unwrap().unwrap();
        let states: Vec<StepState> = cancelled.steps.iter().map(|step| step.state).collect();
        assert_eq!(
            states,
            [StepState::Cancelled, StepState::Skipped, StepState::Skipped]
        );
        let failing = start(&mut conn, None, "three", start_from, &planned, 20).unwrap();
        ended(&conn, failing, "failed", Some("CUDA out of memory"));
        advance(&mut conn, 21).unwrap();
        let failed = run_view(&conn, failing).unwrap().unwrap();
        let states: Vec<StepState> = failed.steps.iter().map(|step| step.state).collect();
        assert_eq!(
            states,
            [StepState::Failed, StepState::Skipped, StepState::Skipped]
        );
        // the edit of the step that failed deleted, it failed all the same
        let edit = failed.steps[0].edit.unwrap();
        let jobs: Vec<i64> = conn
            .prepare("SELECT id FROM jobs WHERE order_id = ?1")
            .unwrap()
            .query_map([edit], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        store::delete(&mut conn, &jobs).unwrap();
        assert_eq!(
            run_view(&conn, failing).unwrap().unwrap().steps[0].state,
            StepState::Failed
        );
    }

    #[test]
    fn the_record_of_a_run_that_ended_is_let_go_of_and_its_pictures_stay() {
        let mut conn = db::memory();
        let start_from = picture(&mut conn);
        let planned = [step("night", recipe(vec![start_from], None))];
        let id = start(&mut conn, None, "one", start_from, &planned, 10).unwrap();
        assert!(
            matches!(forget(&conn, id), Err(Refused::Conflict(_))),
            "while it goes"
        );
        ended(&conn, id, "done", None);
        advance(&mut conn, 11).unwrap();
        let made = run_view(&conn, id).unwrap().unwrap().steps[0]
            .picture
            .unwrap();
        forget(&conn, id).unwrap();
        assert!(run_view(&conn, id).unwrap().is_none());
        assert!(
            store::final_view(&conn, made).unwrap().is_some(),
            "its picture stays"
        );
        assert!(matches!(forget(&conn, id), Err(Refused::NotFound(_))));
    }

    #[test]
    fn a_run_whose_reference_is_gone_fails_at_that_step_and_one_still_to_come_is_held() {
        let mut conn = db::memory();
        let (start_from, reference) = (picture(&mut conn), picture(&mut conn));
        let planned = [
            step("night", recipe(vec![start_from], None)),
            step("with", recipe(vec![0, reference], None)),
        ];
        let id = start(&mut conn, None, "two", start_from, &planned, 10).unwrap();
        assert_eq!(holding(&conn, reference).unwrap(), [id]);
        assert!(holding(&conn, start_from).unwrap().is_empty());
        conn.execute("DELETE FROM jobs WHERE id = ?1", [reference])
            .unwrap();
        ended(&conn, id, "done", None);
        advance(&mut conn, 11).unwrap();
        let failed = run_view(&conn, id).unwrap().unwrap();
        assert_eq!(failed.state, RunState::Failed);
        let error = failed.error.unwrap();
        assert!(
            error.starts_with("step 2 (with): ") && error.contains(&reference.to_string()),
            "{error}"
        );
    }

    #[test]
    fn a_flow_is_kept_of_its_templates_in_their_order_and_its_templates_stay_while_it_does() {
        let conn = db::memory();
        let template = |name: &str| {
            let given = templates::Given {
                name: name.into(),
                reading: None,
                model: None,
                prompt: String::new(),
                references: Vec::new(),
                count: None,
                tool: Some(Operation::Upscale),
                tool_id: None,
                magic_prompt: None,
                snapback: None,
            };
            let checked =
                templates::checked(&image_desk_catalog::Catalog::default(), &given).unwrap();
            templates::keep(&conn, None, &checked, 1).unwrap().id
        };
        let (larger, cut) = (template("larger"), template("cut"));
        let (named, steps) = checked(&Given {
            name: "both".into(),
            reading: Some("りょうほう".into()),
            steps: vec![cut, larger, cut],
        })
        .unwrap();
        let kept = keep(&conn, None, &named, &steps, 5).unwrap();
        let titles: Vec<&str> = kept.steps.iter().map(|step| step.name.as_str()).collect();
        assert_eq!(titles, ["cut", "larger", "cut"]);
        assert_eq!(kept.reading.as_deref(), Some("りょうほう"));
        assert!(
            matches!(
                keep(&conn, None, &named, &steps, 6),
                Err(Refused::Conflict(_))
            ),
            "the name is taken"
        );
        assert!(matches!(
            keep(
                &conn,
                None,
                &templates::named("other", None).unwrap(),
                &[999],
                6
            ),
            Err(Refused::NotFound(_))
        ));
        let refused = templates::delete(&conn, larger).unwrap_err();
        assert!(
            matches!(&refused, Refused::Conflict(why) if why.contains("both")),
            "{refused:?}"
        );
        let changed = keep(&conn, Some(kept.id), &named, &[cut], 7).unwrap();
        assert_eq!((changed.steps.len(), changed.updated), (1, 7));
        templates::delete(&conn, larger).unwrap();
        assert_eq!(list(&conn).unwrap().len(), 1);
        delete(&conn, kept.id).unwrap();
        assert!(get(&conn, kept.id).unwrap().is_none());
        for (steps, told) in [(vec![], "steps"), ((0..11).collect(), "steps")] {
            let error = checked(&Given {
                name: "x".into(),
                reading: None,
                steps,
            })
            .unwrap_err();
            assert!(error.contains(told), "{error}");
        }
    }
}
