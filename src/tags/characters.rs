//! The user's characters: a name (and a reading, if one is given), a memo, the prompts that draw
//! one (a prompt of tags, written the one way prompts are, and a description in words), a voice
//! to be heard with later, and the pictures of the shelf that show one, in their order, each
//! with its role (the front, the whole body, a face). A completion finds them by their name and
//! reading as it finds the sets, and puts in the prompt what the family of the model reads.
use image_desk_catalog::Family;
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};
use serde::{Deserialize, Serialize};

use super::dictionary::Field;
use super::lookup::{Candidate, Refused, forms, ranked};
use super::sets::{self, Named};
use super::text::fold;

type Result<T> = std::result::Result<T, Refused>;

/// How many characters a completion holds at most, besides its tags.
pub const MOST: usize = 5;

/// A character.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Character {
    pub id: i64,
    pub name: String,
    pub reading: Option<String>,
    pub memo: String,
    /// The prompt of tags that draws them, as it was written: it may name LoRAs.
    pub tags: String,
    /// What they look like, in words.
    pub description: String,
    pub voice_id: Option<String>,
    /// The pictures of the shelf that show them, in their order.
    pub pictures: Vec<Held>,
    pub created: i64,
    pub updated: i64,
}

/// A picture of the shelf a character holds, with where it is fetched whole and small.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Held {
    pub id: i64,
    pub role: String,
    pub width: u32,
    pub height: u32,
    pub picture: String,
    pub small: String,
}

/// A picture of the shelf as the user gives it to a character, with its role.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Picked {
    pub id: i64,
    #[serde(default)]
    pub role: String,
}

/// A character as the user gives it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Given {
    pub name: String,
    pub reading: Option<String>,
    pub memo: String,
    pub tags: String,
    pub description: String,
    pub voice_id: Option<String>,
    pub pictures: Vec<Picked>,
}

/// What the user changes of a character, each where it is given; an empty reading or voice
/// lets it go. The pictures given take the place of all of them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Changes {
    pub name: Option<String>,
    pub reading: Option<String>,
    pub memo: Option<String>,
    pub tags: Option<String>,
    pub description: Option<String>,
    pub voice_id: Option<String>,
    pub pictures: Option<Vec<Picked>>,
}

/// A character a completion found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FoundCharacter {
    pub kind: Candidate,
    pub id: i64,
    pub name: String,
    pub reading: Option<String>,
    /// `name` or `reading`.
    pub matched: &'static str,
    /// What is put into the prompt when it is chosen: see [`insert`].
    pub insert: String,
}

/// What a prompt for a model of `family` is written with when a character of `tags` and
/// `description` is chosen: the tags for a family prompted with tags (or none known), the
/// description for one prompted with words, and the other where the one is empty.
#[must_use]
pub fn insert(tags: &str, description: &str, family: Option<Family>) -> String {
    let (tags, description) = (tags.trim(), description.trim());
    let words = family.is_some_and(|family| {
        crate::prompt::syntax(family).prompted == crate::prompt::Prompted::Words
    });
    let (first, other) = if words {
        (description, tags)
    } else {
        (tags, description)
    };
    if first.is_empty() { other } else { first }.to_owned()
}

/// `changes` made to `character`, as the character is then given.
#[must_use]
pub fn changed(character: &Character, changes: Changes) -> Given {
    let kept = |text: Option<String>| text.filter(|text| !text.trim().is_empty());
    Given {
        name: changes.name.unwrap_or_else(|| character.name.clone()),
        reading: match changes.reading {
            Some(reading) => kept(Some(reading)),
            None => character.reading.clone(),
        },
        memo: changes.memo.unwrap_or_else(|| character.memo.clone()),
        tags: changes.tags.unwrap_or_else(|| character.tags.clone()),
        description: changes
            .description
            .unwrap_or_else(|| character.description.clone()),
        voice_id: match changes.voice_id {
            Some(voice) => kept(Some(voice)),
            None => character.voice_id.clone(),
        },
        pictures: changes.pictures.unwrap_or_else(|| {
            character
                .pictures
                .iter()
                .map(|held| Picked {
                    id: held.id,
                    role: held.role.clone(),
                })
                .collect()
        }),
    }
}

/// `given` as it is kept: its name, and the rest trimmed. A picture is held once.
fn checked(given: &Given) -> Result<(Named, Given)> {
    let named = sets::named(&given.name, given.reading.as_deref(), "name")?;
    for (name, text) in [
        ("memo", &given.memo),
        ("tags", &given.tags),
        ("description", &given.description),
    ] {
        crate::prompt::checked(name, text).map_err(Refused::Bad)?;
    }
    let trimmed = |text: &str| text.trim().to_owned();
    if let Some(twice) = given.pictures.iter().enumerate().find_map(|(at, picked)| {
        given.pictures[..at]
            .iter()
            .any(|before| before.id == picked.id)
            .then_some(picked.id)
    }) {
        return Err(Refused::Bad(format!(
            "pictures: picture {twice} is given twice"
        )));
    }
    let kept = Given {
        name: named.name.clone(),
        reading: named.reading.clone(),
        memo: trimmed(&given.memo),
        tags: trimmed(&given.tags),
        description: trimmed(&given.description),
        voice_id: given
            .voice_id
            .as_deref()
            .map(str::trim)
            .filter(|voice| !voice.is_empty())
            .map(str::to_owned),
        pictures: given
            .pictures
            .iter()
            .map(|picked| Picked {
                id: picked.id,
                role: trimmed(&picked.role),
            })
            .collect(),
    };
    Ok((named, kept))
}

/// The columns of a character, as [`character`] reads them.
const COLUMNS: &str = "id, name, reading, memo, tags, description, voice_id, created, updated";

fn character(row: &Row) -> rusqlite::Result<Character> {
    Ok(Character {
        id: row.get("id")?,
        name: row.get("name")?,
        reading: row.get("reading")?,
        memo: row.get("memo")?,
        tags: row.get("tags")?,
        description: row.get("description")?,
        voice_id: row.get("voice_id")?,
        pictures: Vec::new(),
        created: row.get("created")?,
        updated: row.get("updated")?,
    })
}

/// `character` with the pictures it holds.
fn with_pictures(conn: &Connection, mut character: Character) -> Result<Character> {
    let held: Vec<(i64, String)> = conn
        .prepare_cached(
            "SELECT picture, role FROM main.character_pictures WHERE character_id = ?1 \
             ORDER BY position",
        )?
        .query_map([character.id], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, role) in held {
        let view = crate::store::final_view(conn, id)
            .map_err(|error| Refused::Failed(format!("{error:?}")))?;
        let (width, height) = view.map_or((0, 0), |view| (view.width, view.height));
        character.pictures.push(Held {
            id,
            role,
            width,
            height,
            picture: format!("/api/finals/{id}/picture"),
            small: format!("/api/finals/{id}/small"),
        });
    }
    Ok(character)
}

/// Character `id`, if it is there.
///
/// # Errors
///
/// When the database fails.
pub fn get(conn: &Connection, id: i64) -> Result<Option<Character>> {
    let found = conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM main.characters WHERE id = ?1"),
            [id],
            character,
        )
        .optional()?;
    found.map(|found| with_pictures(conn, found)).transpose()
}

/// The characters, the last changed first.
///
/// # Errors
///
/// When the database fails.
pub fn list(conn: &Connection) -> Result<Vec<Character>> {
    let found: Vec<Character> = conn
        .prepare(&format!(
            "SELECT {COLUMNS} FROM main.characters ORDER BY updated DESC, id DESC"
        ))?
        .query_map([], character)?
        .collect::<rusqlite::Result<_>>()?;
    found
        .into_iter()
        .map(|found| with_pictures(conn, found))
        .collect()
}

/// Refuses `pictures` unless each is a finished picture of the shelf, drawn.
fn drawn(conn: &Connection, pictures: &[Picked]) -> Result<()> {
    for picked in pictures {
        let state = conn
            .query_row(
                "SELECT state FROM main.jobs WHERE id = ?1 AND kind = 'final'",
                [picked.id],
                |row| row.get::<_, String>(0),
            )
            .optional()?;
        match state.as_deref() {
            None => {
                return Err(Refused::NotFound(format!(
                    "pictures: there is no finished picture {}",
                    picked.id
                )));
            }
            Some("done") => {}
            Some(state) => {
                return Err(Refused::Conflict(format!(
                    "pictures: picture {} is {state}, not drawn",
                    picked.id
                )));
            }
        }
    }
    Ok(())
}

/// Keeps `given` as character `id` (a new one when there is none), at `now`.
fn keep(conn: &Connection, id: Option<i64>, given: &Given, now: i64) -> Result<Character> {
    let (named, given) = checked(given)?;
    let other: Option<i64> = conn
        .query_row(
            "SELECT id FROM main.characters WHERE folded = ?1",
            [&named.folded],
            |row| row.get(0),
        )
        .optional()?;
    if other.is_some_and(|other| Some(other) != id) {
        return Err(Refused::Conflict(format!(
            "name: another character is named {}",
            named.name
        )));
    }
    drawn(conn, &given.pictures)?;
    let tx = conn.unchecked_transaction()?;
    let id = if let Some(id) = id {
        let changed = tx.execute(
            "UPDATE main.characters SET name = ?2, folded = ?3, reading = ?4, memo = ?5, \
             tags = ?6, description = ?7, voice_id = ?8, updated = ?9 WHERE id = ?1",
            params![
                id,
                named.name,
                named.folded,
                named.reading,
                given.memo,
                given.tags,
                given.description,
                given.voice_id,
                now
            ],
        )?;
        if changed == 0 {
            return Err(Refused::NotFound(format!("there is no character {id}")));
        }
        tx.execute(
            "DELETE FROM main.character_terms WHERE character_id = ?1",
            [id],
        )?;
        tx.execute(
            "DELETE FROM main.character_pictures WHERE character_id = ?1",
            [id],
        )?;
        id
    } else {
        tx.execute(
            "INSERT INTO main.characters (name, folded, reading, memo, tags, description, \
             voice_id, created, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8)",
            params![
                named.name,
                named.folded,
                named.reading,
                given.memo,
                given.tags,
                given.description,
                given.voice_id,
                now
            ],
        )?;
        tx.last_insert_rowid()
    };
    {
        let mut add = tx.prepare(
            "INSERT OR IGNORE INTO main.character_terms (term, character_id, field, place) \
             VALUES (?1, ?2, ?3, ?4)",
        )?;
        for term in sets::terms(&named) {
            add.execute(params![term.text, id, term.field as u8, term.place as u8])?;
        }
        let mut hold = tx.prepare(
            "INSERT INTO main.character_pictures (character_id, position, picture, role) \
             VALUES (?1, ?2, ?3, ?4)",
        )?;
        for (position, picked) in given.pictures.iter().enumerate() {
            let position = i64::try_from(position).unwrap_or(i64::MAX);
            hold.execute(params![id, position, picked.id, picked.role])?;
        }
    }
    tx.commit()?;
    get(conn, id)?.ok_or_else(|| Refused::Failed(format!("character {id} is gone")))
}

/// Keeps `given` as a new character at `now`.
///
/// # Errors
///
/// [`Refused::Bad`] when the name is missing, the reading is not in kana or a picture is given
/// twice; [`Refused::Conflict`] when another character has the name or a picture is not drawn;
/// [`Refused::NotFound`] when a picture is not on the shelf.
pub fn create(conn: &Connection, given: &Given, now: i64) -> Result<Character> {
    keep(conn, None, given, now)
}

/// Keeps `given` as character `id` at `now`.
///
/// # Errors
///
/// As [`create`], and [`Refused::NotFound`] when there is no such character.
pub fn update(conn: &Connection, id: i64, given: &Given, now: i64) -> Result<Character> {
    keep(conn, Some(id), given, now)
}

/// Removes character `id`. The pictures it held stay on the shelf.
///
/// # Errors
///
/// [`Refused::NotFound`] when there is no such character.
pub fn delete(conn: &Connection, id: i64) -> Result<()> {
    if conn.execute("DELETE FROM main.characters WHERE id = ?1", [id])? == 0 {
        return Err(Refused::NotFound(format!("there is no character {id}")));
    }
    Ok(())
}

/// The characters `typed` finds by their name or reading, as the sets are found, each with how
/// it was found (see [`sets::search`]), with what to put in a prompt for a model of `family`:
/// the best found first, then the last changed, at most `most`.
///
/// # Errors
///
/// When the database fails.
pub fn search(
    conn: &Connection,
    typed: &str,
    most: usize,
    family: Option<Family>,
) -> Result<Vec<(u8, FoundCharacter)>> {
    let folded = fold(typed);
    if folded.is_empty() || most == 0 {
        return Ok(Vec::new());
    }
    let (arms, values) = ranked(&forms(&folded), "character_id", "main.character_terms", "");
    let mut found = conn.prepare(&format!(
        "SELECT c.id, c.name, c.reading, c.tags, c.description, m.rank FROM \
         (SELECT character_id, min(rank) AS rank FROM ({arms}) GROUP BY character_id) m \
         JOIN main.characters c ON c.id = m.character_id \
         ORDER BY m.rank / 8, c.updated DESC, c.id DESC LIMIT {most}"
    ))?;
    let characters = found
        .query_map(params_from_iter(values), |row| {
            let rank: i64 = row.get("rank")?;
            let tags: String = row.get("tags")?;
            let description: String = row.get("description")?;
            Ok((
                u8::try_from(rank / 8).unwrap_or(u8::MAX),
                FoundCharacter {
                    kind: Candidate::Character,
                    id: row.get("id")?,
                    name: row.get("name")?,
                    reading: row.get("reading")?,
                    matched: if rank % 8 == Field::Reading as i64 {
                        "reading"
                    } else {
                        "name"
                    },
                    insert: insert(&tags, &description, family),
                },
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(characters)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tags::lookup;

    fn desk() -> Connection {
        let conn = crate::db::memory();
        // no dictionary: the characters work without one
        lookup::attach(&conn, std::path::Path::new("missing.sqlite3"), false).unwrap();
        conn
    }

    /// A picture brought onto the shelf of `conn`, of `width` by `height`.
    fn brought(conn: &mut Connection, width: u32, height: u32) -> i64 {
        crate::store::import(conn, "a.png", (width, height), 1).unwrap()
    }

    fn picked(id: i64, role: &str) -> Picked {
        Picked {
            id,
            role: role.into(),
        }
    }

    fn given(name: &str, pictures: Vec<Picked>) -> Given {
        Given {
            name: name.into(),
            reading: Some("ミホン".into()),
            memo: " a sample ".into(),
            tags: "red hair, <lora:sample:0.8>".into(),
            description: "a girl with red hair".into(),
            voice_id: Some("voice-1".into()),
            pictures,
        }
    }

    #[test]
    fn a_character_is_kept_with_its_pictures_in_their_order_changed_and_removed() {
        let mut conn = desk();
        let (front, face) = (brought(&mut conn, 832, 1216), brought(&mut conn, 512, 512));
        let made = create(
            &conn,
            &given(
                "  Sample  One ",
                vec![picked(front, " front "), picked(face, "face")],
            ),
            10,
        )
        .unwrap();
        assert_eq!(
            (
                made.name.as_str(),
                made.reading.as_deref(),
                made.memo.as_str(),
                made.voice_id.as_deref()
            ),
            ("Sample One", Some("みほん"), "a sample", Some("voice-1"))
        );
        assert_eq!(
            made.pictures,
            [
                Held {
                    id: front,
                    role: "front".into(),
                    width: 832,
                    height: 1216,
                    picture: format!("/api/finals/{front}/picture"),
                    small: format!("/api/finals/{front}/small"),
                },
                Held {
                    id: face,
                    role: "face".into(),
                    width: 512,
                    height: 512,
                    picture: format!("/api/finals/{face}/picture"),
                    small: format!("/api/finals/{face}/small"),
                },
            ]
        );
        assert_eq!(list(&conn).unwrap(), std::slice::from_ref(&made));
        assert_eq!(get(&conn, made.id).unwrap(), Some(made.clone()));

        // turned round, a role changed, one taken off and another added
        let third = brought(&mut conn, 640, 480);
        let asked = Changes {
            pictures: Some(vec![picked(face, "smile"), picked(third, "")]),
            reading: Some(String::new()),
            ..Changes::default()
        };
        let after = update(&conn, made.id, &changed(&made, asked), 20).unwrap();
        let held: Vec<(i64, &str)> = after
            .pictures
            .iter()
            .map(|held| (held.id, held.role.as_str()))
            .collect();
        assert_eq!(held, [(face, "smile"), (third, "")]);
        assert_eq!(
            (after.reading, after.updated, after.tags),
            (None, 20, made.tags)
        );
        assert_eq!(
            crate::store::holders(&conn, front).unwrap(),
            Vec::<String>::new()
        );
        assert_eq!(crate::store::holders(&conn, face).unwrap(), ["Sample One"]);

        delete(&conn, made.id).unwrap();
        assert_eq!(get(&conn, made.id).unwrap(), None);
        assert!(
            crate::store::final_view(&conn, face).unwrap().is_some(),
            "the picture stays"
        );
        assert!(matches!(delete(&conn, made.id), Err(Refused::NotFound(_))));
    }

    #[test]
    fn a_character_is_refused_for_a_name_another_has_or_pictures_it_cannot_hold() {
        let mut conn = desk();
        let picture = brought(&mut conn, 64, 64);
        create(&conn, &given("Sample One", vec![picked(picture, "")]), 10).unwrap();
        let refused = |given: Given| create(&conn, &given, 11).unwrap_err();
        assert!(matches!(
            refused(given("sample_one", Vec::new())),
            Refused::Conflict(_)
        ));
        assert!(matches!(refused(given(" ", Vec::new())), Refused::Bad(_)));
        let long = "a, ".repeat(crate::prompt::MOST);
        for given in [
            Given {
                tags: long.clone(),
                ..given("Two", Vec::new())
            },
            Given {
                description: long.clone(),
                ..given("Two", Vec::new())
            },
            Given {
                memo: long.clone(),
                ..given("Two", Vec::new())
            },
        ] {
            assert!(matches!(refused(given), Refused::Bad(_)));
        }
        assert!(matches!(
            refused(Given {
                reading: Some("mihon".into()),
                ..given("Two", Vec::new())
            }),
            Refused::Bad(_)
        ));
        assert!(matches!(
            refused(given(
                "Two",
                vec![picked(picture, "a"), picked(picture, "b")]
            )),
            Refused::Bad(_)
        ));
        assert!(matches!(
            refused(given("Two", vec![picked(999, "")])),
            Refused::NotFound(_)
        ));
        assert_eq!(list(&conn).unwrap().len(), 1);
    }

    #[test]
    fn a_character_puts_in_a_prompt_what_the_family_of_the_model_reads() {
        let (tags, words) = ("red hair, smile", "a girl with red hair");
        assert_eq!(insert(tags, words, Some(Family::Sdxl)), tags);
        assert_eq!(insert(tags, words, Some(Family::Anima)), tags);
        assert_eq!(insert(tags, words, Some(Family::Krea2)), words);
        assert_eq!(insert(tags, words, Some(Family::QwenImage21)), words);
        assert_eq!(insert(tags, words, None), tags, "no model chosen");
        assert_eq!(
            insert(" ", words, Some(Family::Sdxl)),
            words,
            "the one there is"
        );
        assert_eq!(insert(tags, "", Some(Family::PH3Image)), tags);
    }

    #[test]
    fn a_completion_finds_a_character_by_name_or_reading() {
        let conn = desk();
        create(&conn, &given("Sample One", Vec::new()), 10).unwrap();
        let found = |typed: &str, family| search(&conn, typed, MOST, family).unwrap();
        let by_name = found("sample", Some(Family::Krea2));
        assert_eq!(by_name.len(), 1);
        assert_eq!(
            (by_name[0].1.matched, by_name[0].1.insert.as_str()),
            ("name", "a girl with red hair")
        );
        let by_reading = found("mihon", Some(Family::Sdxl));
        assert_eq!(
            (by_reading[0].1.matched, by_reading[0].1.insert.as_str()),
            ("reading", "red hair, <lora:sample:0.8>")
        );
        assert!(found("lighthouse", None).is_empty());
        assert_eq!(
            serde_json::to_value(&by_name[0].1).unwrap()["kind"],
            "character"
        );
    }
}
