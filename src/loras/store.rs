//! The LoRAs as the database keeps them, and the key of Civitai.
use image_desk_catalog::Family;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use super::civitai::{Image, Version};
use crate::tags::lookup::Refused;

type Result<T> = std::result::Result<T, Refused>;

/// The folder of the `loras` of ComfyUI the desks keep their LoRAs in, each in a folder of its
/// own in it (see [`file_of`]).
pub const FOLDER: &str = "loras/image-desk";

/// The strength a LoRA is drawn at when a prompt does not tell.
pub const STRENGTH: f64 = 1.0;

/// Where the fetch of a LoRA stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// To be fetched, after those before it.
    Waiting,
    Fetching,
    /// Fetched and checked: it can be drawn with.
    Ready,
    Failed,
    /// Stopped by the user: what came is kept.
    Stopped,
}

/// A LoRA.
#[derive(Debug, Clone, PartialEq)]
pub struct Lora {
    pub id: i64,
    pub name: String,
    /// The site it was asked for at (`https://civitai.com`).
    pub site: String,
    pub model_id: u64,
    pub version_id: u64,
    pub title: String,
    pub version: String,
    pub base_model: String,
    pub family: Option<Family>,
    pub trained_words: Vec<String>,
    pub images: Vec<Image>,
    pub strength: f64,
    /// Its path in the models folder of ComfyUI.
    pub file: String,
    pub url: String,
    pub sha256: String,
    pub size: u64,
    pub state: State,
    pub error: Option<String>,
    pub created: i64,
    pub updated: i64,
}

/// What the user changes of a LoRA, each where it is given.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Changes {
    pub name: Option<String>,
    pub strength: Option<f64>,
    pub trained_words: Option<Vec<String>>,
    pub family: Option<Chosen>,
}

/// The family the user chose for a LoRA: `None` leaves it undecided.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct Chosen(pub Option<Family>);

/// The file of the version `version_id` in the models folder of ComfyUI, as the desk of the
/// database `instance` installs it: in a folder of that desk, named by the number of its
/// database, so that desks that share a ComfyUI (and its models folder) never share a LoRA,
/// nor its part while it is fetched. A LoRA installed before keeps the file it was given.
#[must_use]
pub fn file_of(instance: u64, version_id: u64) -> String {
    format!("{FOLDER}/{instance:016x}/civitai-{version_id}.safetensors")
}

/// Adds the LoRA of `version`, asked for at `site`, as `name`, at `now`, to be fetched.
///
/// # Errors
///
/// [`Refused::Conflict`] when the version is there already, or the name is another's.
pub fn add(
    conn: &Connection,
    version: &Version,
    site: &str,
    name: &str,
    family: Option<Family>,
    now: i64,
) -> Result<Lora> {
    if taken(conn, name)? {
        return Err(Refused::Conflict(format!(
            "name: another LoRA is named {name}"
        )));
    }
    let there: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM main.loras WHERE version_id = ?1)",
        [version.id.cast_signed()],
        |row| row.get(0),
    )?;
    if there {
        return Err(Refused::Conflict(format!(
            "version {} of model {} is installed already",
            version.id, version.model
        )));
    }
    let instance: i64 = conn.query_row("SELECT instance FROM main.desk", [], |row| row.get(0))?;
    conn.execute(
        "INSERT INTO main.loras (name, site, model_id, version_id, title, version, base_model, \
         family, trained_words, images, strength, file, url, sha256, size, state, created, \
         updated) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, \
         'waiting', ?16, ?16)",
        params![
            name,
            site,
            version.model.cast_signed(),
            version.id.cast_signed(),
            version.title,
            version.name,
            version.base_model,
            family.map(word),
            json(&version.trained_words),
            json(&version.images),
            STRENGTH,
            file_of(instance.cast_unsigned(), version.id),
            version.file.url,
            version.file.sha256,
            version.file.size.cast_signed(),
            now,
        ],
    )?;
    get(conn, conn.last_insert_rowid())?
        .ok_or_else(|| Refused::Failed("the LoRA added is gone".to_owned()))
}

/// `value` as JSON.
fn json(value: &impl Serialize) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

/// The word the database and the API name `family` by.
#[must_use]
pub fn word(family: Family) -> String {
    match serde_json::to_value(family) {
        Ok(serde_json::Value::String(word)) => word,
        _ => String::new(),
    }
}

/// What a JSON column of `row` holds.
fn parsed<T: serde::de::DeserializeOwned>(row: &Row, column: &str) -> rusqlite::Result<T> {
    let text: String = row.get(column)?;
    serde_json::from_str(&text).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
    })
}

/// The columns of a LoRA, as [`lora`] reads them.
const COLUMNS: &str = "id, name, site, model_id, version_id, title, version, base_model, family, \
                       trained_words, images, strength, file, url, sha256, size, state, error, \
                       created, updated";

fn lora(row: &Row) -> rusqlite::Result<Lora> {
    let family: Option<String> = row.get("family")?;
    let state: String = row.get("state")?;
    let named = |text: String| -> rusqlite::Result<serde_json::Value> {
        Ok(serde_json::Value::String(text))
    };
    let state = serde_json::from_value(named(state)?).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
    })?;
    Ok(Lora {
        id: row.get("id")?,
        name: row.get("name")?,
        site: row.get("site")?,
        model_id: row.get::<_, i64>("model_id")?.cast_unsigned(),
        version_id: row.get::<_, i64>("version_id")?.cast_unsigned(),
        title: row.get("title")?,
        version: row.get("version")?,
        base_model: row.get("base_model")?,
        family: family
            .and_then(|family| serde_json::from_value(serde_json::Value::String(family)).ok()),
        trained_words: parsed(row, "trained_words")?,
        images: parsed(row, "images")?,
        strength: row.get("strength")?,
        file: row.get("file")?,
        url: row.get("url")?,
        sha256: row.get("sha256")?,
        size: row.get::<_, i64>("size")?.cast_unsigned(),
        state,
        error: row.get("error")?,
        created: row.get("created")?,
        updated: row.get("updated")?,
    })
}

/// The LoRAs, the last added first.
///
/// # Errors
///
/// When the database fails.
pub fn list(conn: &Connection) -> Result<Vec<Lora>> {
    let mut listed = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM main.loras ORDER BY id DESC"
    ))?;
    let loras = listed
        .query_map([], lora)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(loras)
}

/// LoRA `id`, if it is there.
///
/// # Errors
///
/// When the database fails.
pub fn get(conn: &Connection, id: i64) -> Result<Option<Lora>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM main.loras WHERE id = ?1"),
            [id],
            lora,
        )
        .optional()?)
}

/// The LoRA named `name` (in any case), if there is one.
///
/// # Errors
///
/// When the database fails.
pub fn named(conn: &Connection, name: &str) -> Result<Option<Lora>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM main.loras WHERE name = ?1"),
            [name.trim().to_lowercase()],
            lora,
        )
        .optional()?)
}

/// Whether a LoRA is named `name`.
///
/// # Errors
///
/// When the database fails.
pub fn taken(conn: &Connection, name: &str) -> Result<bool> {
    Ok(named(conn, name)?.is_some())
}

/// Keeps `changes` of LoRA `id` at `now`.
///
/// # Errors
///
/// [`Refused::NotFound`] when there is no such LoRA, [`Refused::Bad`] when a change is not of
/// its form, and [`Refused::Conflict`] when the name is another's.
pub fn change(conn: &Connection, id: i64, changes: &Changes, now: i64) -> Result<Lora> {
    let mut lora =
        get(conn, id)?.ok_or_else(|| Refused::NotFound(format!("there is no LoRA {id}")))?;
    if let Some(name) = &changes.name {
        let name = super::civitai::checked_name(name).map_err(Refused::Bad)?;
        if named(conn, &name)?.is_some_and(|other| other.id != id) {
            return Err(Refused::Conflict(format!(
                "name: another LoRA is named {name}"
            )));
        }
        lora.name = name;
    }
    if let Some(strength) = changes.strength {
        if !strength.is_finite() || strength.abs() > STRENGTH_MOST {
            return Err(Refused::Bad(format!(
                "strength: {strength} is not from -{STRENGTH_MOST} to {STRENGTH_MOST}"
            )));
        }
        lora.strength = strength;
    }
    if let Some(words) = &changes.trained_words {
        lora.trained_words = words
            .iter()
            .map(|word| word.trim().to_owned())
            .filter(|word| !word.is_empty())
            .collect();
    }
    if let Some(Chosen(family)) = changes.family {
        lora.family = family;
    }
    conn.execute(
        "UPDATE main.loras SET name = ?2, strength = ?3, trained_words = ?4, family = ?5, \
         updated = ?6 WHERE id = ?1",
        params![
            id,
            lora.name,
            lora.strength,
            json(&lora.trained_words),
            lora.family.map(word),
            now
        ],
    )?;
    get(conn, id)?.ok_or_else(|| Refused::NotFound(format!("there is no LoRA {id}")))
}

/// The strength of a LoRA is from minus this to this.
pub const STRENGTH_MOST: f64 = 5.0;

/// Has the fetch of LoRA `id` stand at `state`, failed for `error`, at `now`. Answers whether
/// it is there.
///
/// # Errors
///
/// When the database fails.
pub fn stand(
    conn: &Connection,
    id: i64,
    state: State,
    error: Option<&str>,
    now: i64,
) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE main.loras SET state = ?2, error = ?3, updated = ?4 WHERE id = ?1",
        params![id, state_word(state)?, error, now],
    )? == 1)
}

/// Has the fetch of LoRA `id` stand at `to` at `now`, if it stands at one of `from`. Answers
/// whether it moved.
///
/// # Errors
///
/// When the database fails.
pub fn shift(conn: &Connection, id: i64, from: &[State], to: State, now: i64) -> Result<bool> {
    Ok(conn.execute(
        "UPDATE main.loras SET state = ?2, error = NULL, updated = ?3 \
         WHERE id = ?1 AND state IN (SELECT value FROM json_each(?4))",
        params![id, state_word(to)?, now, json(&from)],
    )? == 1)
}

/// The word the database keeps `state` by.
fn state_word(state: State) -> Result<String> {
    match serde_json::to_value(state) {
        Ok(serde_json::Value::String(word)) => Ok(word),
        _ => Err(Refused::Failed("a state is a word".to_owned())),
    }
}

/// The LoRA to fetch next: the first waiting.
///
/// # Errors
///
/// When the database fails.
pub fn next(conn: &Connection) -> Result<Option<Lora>> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {COLUMNS} FROM main.loras WHERE state = 'waiting' ORDER BY id LIMIT 1"
            ),
            [],
            lora,
        )
        .optional()?)
}

/// Has the fetches a stop of the desk cut off wait to be taken up again.
///
/// # Errors
///
/// When the database fails.
pub fn resume_cut(conn: &Connection, now: i64) -> Result<usize> {
    Ok(conn.execute(
        "UPDATE main.loras SET state = 'waiting', updated = ?1 WHERE state = 'fetching'",
        [now],
    )?)
}

/// Removes LoRA `id`; answers whether it was there.
///
/// # Errors
///
/// When the database fails.
pub fn delete(conn: &Connection, id: i64) -> Result<bool> {
    Ok(conn.execute("DELETE FROM main.loras WHERE id = ?1", [id])? == 1)
}

/// The name the key of Civitai is kept by.
const KEY: &str = "civitai_key";

/// The key of Civitai, if the user gave one.
///
/// # Errors
///
/// When the database fails.
pub fn key(conn: &Connection) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM main.secrets WHERE name = ?1",
            [KEY],
            |row| row.get(0),
        )
        .optional()?)
}

/// Keeps `key` as the key of Civitai, or lets it go when `None`.
///
/// # Errors
///
/// [`Refused::Bad`] when the key is empty.
pub fn set_key(conn: &Connection, key: Option<&str>) -> Result<()> {
    match key.map(str::trim) {
        Some("") => Err(Refused::Bad("key: the key is empty".to_owned())),
        Some(key) => {
            conn.execute(
                "INSERT INTO main.secrets (name, value) VALUES (?1, ?2) \
                 ON CONFLICT (name) DO UPDATE SET value = excluded.value",
                params![KEY, key],
            )?;
            Ok(())
        }
        None => {
            conn.execute("DELETE FROM main.secrets WHERE name = ?1", [KEY])?;
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loras::civitai::Download;

    fn version(id: u64) -> Version {
        Version {
            model: 100,
            id,
            title: "Sample Lighthouse Style".into(),
            name: "v1".into(),
            base_model: "Illustrious".into(),
            trained_words: vec!["sample style".into()],
            file: Download {
                name: "sample.safetensors".into(),
                url: format!("https://civitai.com/api/download/models/{id}"),
                sha256: "ab".repeat(32),
                size: 2560,
            },
            images: vec![Image {
                url: "https://image.example/a.jpeg".into(),
                level: 1,
            }],
        }
    }

    fn added(conn: &Connection, id: u64, name: &str) -> Lora {
        add(
            conn,
            &version(id),
            "https://civitai.com",
            name,
            Some(Family::Sdxl),
            10,
        )
        .unwrap()
    }

    #[test]
    fn a_lora_lies_in_a_folder_of_the_desk_that_installed_it_and_one_from_before_where_it_was() {
        assert_eq!(
            file_of(0x0123_4567_89ab_cdef, 678),
            "loras/image-desk/0123456789abcdef/civitai-678.safetensors"
        );
        // two desks on one ComfyUI install the same version each into a file of its own
        let (one, other) = (crate::db::memory(), crate::db::memory());
        let (one, other) = (added(&one, 678, "sample"), added(&other, 678, "sample"));
        assert_ne!(one.file, other.file);
        assert!(one.file.starts_with("loras/image-desk/"), "{}", one.file);
        // one installed before is drawn from, and deleted, where it lies
        let conn = crate::db::memory();
        let earlier = added(&conn, 679, "earlier");
        conn.execute(
            "UPDATE main.loras SET file = 'loras/image-desk/civitai-679.safetensors' WHERE id = ?1",
            [earlier.id],
        )
        .unwrap();
        assert_eq!(
            get(&conn, earlier.id).unwrap().unwrap().file,
            "loras/image-desk/civitai-679.safetensors"
        );
    }

    #[test]
    fn a_lora_is_added_to_wait_for_its_fetch_with_what_civitai_tells_of_it() {
        let conn = crate::db::memory();
        let lora = added(&conn, 678, "sample");
        assert_eq!(
            lora,
            Lora {
                id: lora.id,
                name: "sample".into(),
                site: "https://civitai.com".into(),
                model_id: 100,
                version_id: 678,
                title: "Sample Lighthouse Style".into(),
                version: "v1".into(),
                base_model: "Illustrious".into(),
                family: Some(Family::Sdxl),
                trained_words: vec!["sample style".into()],
                images: version(678).images,
                strength: STRENGTH,
                file: file_of(crate::store::instance(&conn).unwrap(), 678),
                url: "https://civitai.com/api/download/models/678".into(),
                sha256: "ab".repeat(32),
                size: 2560,
                state: State::Waiting,
                error: None,
                created: 10,
                updated: 10,
            }
        );
        assert_eq!(get(&conn, lora.id).unwrap(), Some(lora.clone()));
        assert_eq!(
            named(&conn, "SAMPLE").unwrap().map(|found| found.id),
            Some(lora.id)
        );
        assert!(taken(&conn, "sample").unwrap() && !taken(&conn, "other").unwrap());
    }

    #[test]
    fn a_version_or_a_name_is_added_once() {
        let conn = crate::db::memory();
        added(&conn, 678, "sample");
        let again = add(
            &conn,
            &version(678),
            "https://civitai.red",
            "other",
            None,
            11,
        );
        assert!(matches!(again, Err(Refused::Conflict(_))), "{again:?}");
        let named_alike = add(
            &conn,
            &version(679),
            "https://civitai.com",
            "sample",
            None,
            11,
        );
        assert!(
            matches!(named_alike, Err(Refused::Conflict(_))),
            "{named_alike:?}"
        );
        assert_eq!(list(&conn).unwrap().len(), 1);
    }

    #[test]
    fn the_loras_are_listed_the_last_added_first() {
        let conn = crate::db::memory();
        added(&conn, 1, "one");
        added(&conn, 2, "two");
        let names: Vec<String> = list(&conn)
            .unwrap()
            .into_iter()
            .map(|lora| lora.name)
            .collect();
        assert_eq!(names, ["two", "one"]);
    }

    #[test]
    fn the_name_strength_words_and_family_are_the_users_to_change() {
        let conn = crate::db::memory();
        let lora = added(&conn, 678, "sample");
        added(&conn, 679, "other");
        let changes = Changes {
            name: Some(" Sea_View ".into()),
            strength: Some(0.7),
            trained_words: Some(vec![" a lighthouse ".into(), String::new()]),
            family: Some(Chosen(None)),
        };
        let after = change(&conn, lora.id, &changes, 20).unwrap();
        assert_eq!(
            (
                after.name.as_str(),
                after.strength,
                after.trained_words.clone(),
                after.family,
                after.updated
            ),
            ("sea_view", 0.7, vec!["a lighthouse".to_owned()], None, 20)
        );
        let family = Changes {
            family: Some(Chosen(Some(Family::Anima))),
            ..Changes::default()
        };
        assert_eq!(
            change(&conn, lora.id, &family, 21).unwrap().family,
            Some(Family::Anima)
        );
        for wrong in [
            Changes {
                name: Some("sea view".into()),
                ..Changes::default()
            },
            Changes {
                strength: Some(f64::NAN),
                ..Changes::default()
            },
            Changes {
                strength: Some(-6.0),
                ..Changes::default()
            },
        ] {
            assert!(
                matches!(change(&conn, lora.id, &wrong, 22), Err(Refused::Bad(_))),
                "{wrong:?}"
            );
        }
        let taken = Changes {
            name: Some("other".into()),
            ..Changes::default()
        };
        assert!(matches!(
            change(&conn, lora.id, &taken, 22),
            Err(Refused::Conflict(_))
        ));
        assert!(matches!(
            change(&conn, 999, &Changes::default(), 22),
            Err(Refused::NotFound(_))
        ));
    }

    #[test]
    fn the_fetches_are_taken_in_the_order_they_were_asked_for_and_stand_as_told() {
        let conn = crate::db::memory();
        let first = added(&conn, 1, "one");
        let second = added(&conn, 2, "two");
        assert_eq!(next(&conn).unwrap().map(|lora| lora.id), Some(first.id));
        assert!(stand(&conn, first.id, State::Fetching, None, 30).unwrap());
        assert_eq!(next(&conn).unwrap().map(|lora| lora.id), Some(second.id));
        assert!(stand(&conn, second.id, State::Failed, Some("HTTP 404"), 31).unwrap());
        let failed = get(&conn, second.id).unwrap().unwrap();
        assert_eq!(
            (failed.state, failed.error.as_deref(), failed.updated),
            (State::Failed, Some("HTTP 404"), 31)
        );
        assert_eq!(next(&conn).unwrap(), None);
        // a stop of the desk cut the first off
        assert_eq!(resume_cut(&conn, 40).unwrap(), 1);
        assert_eq!(next(&conn).unwrap().map(|lora| lora.id), Some(first.id));
        assert!(stand(&conn, first.id, State::Ready, None, 41).unwrap());
        assert_eq!(get(&conn, first.id).unwrap().unwrap().error, None);
        assert!(delete(&conn, first.id).unwrap());
        assert!(!delete(&conn, first.id).unwrap());
        assert!(!stand(&conn, first.id, State::Ready, None, 42).unwrap());
    }

    #[test]
    fn a_fetch_moves_on_only_from_where_it_was_seen_to_stand() {
        let conn = crate::db::memory();
        let lora = added(&conn, 1, "one");
        // stopped by the user before the fetch began: it does not begin
        assert!(shift(&conn, lora.id, &[State::Waiting], State::Stopped, 30).unwrap());
        assert!(!shift(&conn, lora.id, &[State::Waiting], State::Fetching, 31).unwrap());
        let stopped = get(&conn, lora.id).unwrap().unwrap();
        assert_eq!((stopped.state, stopped.updated), (State::Stopped, 30));
        assert!(
            shift(
                &conn,
                lora.id,
                &[State::Stopped, State::Failed],
                State::Waiting,
                32
            )
            .unwrap()
        );
        assert!(shift(&conn, lora.id, &[State::Waiting], State::Fetching, 33).unwrap());
        assert!(!shift(&conn, 999, &[State::Fetching], State::Ready, 34).unwrap());
    }

    #[test]
    fn the_key_of_civitai_is_kept_and_let_go() {
        let conn = crate::db::memory();
        assert_eq!(key(&conn).unwrap(), None);
        set_key(&conn, Some(" secret ")).unwrap();
        assert_eq!(key(&conn).unwrap().as_deref(), Some("secret"));
        set_key(&conn, Some("other")).unwrap();
        assert_eq!(key(&conn).unwrap().as_deref(), Some("other"));
        assert!(matches!(set_key(&conn, Some("  ")), Err(Refused::Bad(_))));
        set_key(&conn, None).unwrap();
        assert_eq!(key(&conn).unwrap(), None);
    }
}
