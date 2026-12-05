//! The user's prompt sets: a prompt, written the one way prompts are, kept under a label (and a
//! reading in kana, if the user gives one) to be put into a prompt whole. A completion finds
//! them by their label and reading as it finds tags, and puts them first.
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};
use serde::{Deserialize, Serialize};

use super::characters::FoundCharacter;
use super::dictionary::{self, Field};
use super::lookup::{Candidate, Found, Refused, forms, ranked};
use super::text::{fold, hiragana, is_japanese, is_kana};
use crate::loras::FoundLora;

type Result<T> = std::result::Result<T, Refused>;

/// How many sets a completion holds at most, besides its tags.
pub const MOST: usize = 5;

/// The category of a prompt set.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Character,
    Composition,
    Pose,
    Style,
    #[default]
    Other,
}

impl Category {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Character => "character",
            Self::Composition => "composition",
            Self::Pose => "pose",
            Self::Style => "style",
            Self::Other => "other",
        }
    }

    /// Parses a category name from storage or query parameters.
    ///
    /// # Errors
    ///
    /// [`Refused::Bad`] when `text` is not a known category.
    pub fn parse(text: &str) -> Result<Self> {
        match text {
            "character" => Ok(Self::Character),
            "composition" => Ok(Self::Composition),
            "pose" => Ok(Self::Pose),
            "style" => Ok(Self::Style),
            "other" => Ok(Self::Other),
            _ => Err(Refused::Bad(format!("category: unknown category `{text}`"))),
        }
    }
}

/// A prompt set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Set {
    pub id: i64,
    pub label: String,
    pub reading: Option<String>,
    /// The prompt, as it was written.
    pub body: String,
    pub category: Category,
    /// When it was made and changed last: Unix time in milliseconds.
    pub created: i64,
    pub updated: i64,
}

/// A prompt set as the user gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Given {
    pub label: String,
    pub reading: Option<String>,
    pub body: String,
    pub category: Category,
}

/// A set a completion found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FoundSet {
    pub kind: Candidate,
    pub id: i64,
    pub label: String,
    pub reading: Option<String>,
    /// `label` or `reading`.
    pub matched: &'static str,
    /// What is put into the prompt when it is chosen: the prompt of the set.
    pub insert: String,
}

/// A candidate of a completion: a tag or a set.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Suggestion {
    Tag(Found),
    Set(FoundSet),
    Lora(FoundLora),
    Character(FoundCharacter),
}

/// The sets, optionally filtered by `category`, the last changed first.
///
/// # Errors
///
/// When the database fails.
pub fn list(conn: &Connection, category: Option<Category>) -> Result<Vec<Set>> {
    if let Some(category) = category {
        let mut listed = conn.prepare(&format!(
            "SELECT {COLUMNS} FROM main.prompt_sets WHERE category = ?1 \
             ORDER BY updated DESC, id DESC"
        ))?;
        let sets = listed
            .query_map([category.as_str()], set)?
            .collect::<rusqlite::Result<_>>()?;
        return Ok(sets);
    }
    let mut listed = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM main.prompt_sets ORDER BY updated DESC, id DESC"
    ))?;
    let sets = listed
        .query_map([], set)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(sets)
}

/// The columns of a set, as [`set`] reads them.
const COLUMNS: &str = "id, label, reading, body, category, created, updated";

fn set(row: &Row) -> rusqlite::Result<Set> {
    let raw: String = row.get("category")?;
    let category = Category::parse(&raw).map_err(|_| {
        rusqlite::Error::FromSqlConversionFailure(
            0,
            rusqlite::types::Type::Text,
            format!("unknown set category `{raw}`").into(),
        )
    })?;
    Ok(Set {
        id: row.get("id")?,
        label: row.get("label")?,
        reading: row.get("reading")?,
        body: row.get("body")?,
        category,
        created: row.get("created")?,
        updated: row.get("updated")?,
    })
}

/// Set `id`, if it is there.
fn one(conn: &Connection, id: i64) -> Result<Option<Set>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM main.prompt_sets WHERE id = ?1"),
            [id],
            set,
        )
        .optional()?)
}

/// A name a set or a character is kept under: as it was written, with its spaces evened out;
/// as names are told apart; and its reading, in hiragana.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub name: String,
    pub folded: String,
    pub reading: Option<String>,
}

/// The name `name` read `reading` as it is kept; `field` is what the name is called where it
/// is refused.
///
/// # Errors
///
/// [`Refused::Bad`] when there is no name, or the reading is not in kana.
pub fn named(name: &str, reading: Option<&str>, field: &str) -> Result<Named> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err(Refused::Bad(format!("{field}: it is empty")));
    }
    let reading = match reading.map(str::trim) {
        Some(reading) if !reading.is_empty() => {
            if !reading.chars().all(is_kana) {
                return Err(Refused::Bad("reading: write it in kana".to_owned()));
            }
            Some(hiragana(reading))
        }
        _ => None,
    };
    Ok(Named {
        folded: fold(&name),
        name,
        reading,
    })
}

/// What `named` is looked up by, as a tag is by its name, Japanese name and reading: a name in
/// kana alone reads as it is written.
#[must_use]
pub fn terms(named: &Named) -> Vec<dictionary::Term> {
    let readings: Vec<String> = named
        .reading
        .clone()
        .or_else(|| {
            named
                .name
                .chars()
                .all(is_kana)
                .then(|| hiragana(&named.name))
        })
        .into_iter()
        .collect();
    let japanese = is_japanese(&named.name).then_some(named.name.as_str());
    dictionary::terms(&named.name, &[], japanese, &[], &readings)
}

/// `given` as it is kept: its label named, and its prompt.
fn checked(given: &Given) -> Result<(String, String, Option<String>, String)> {
    let Named {
        name: label,
        folded,
        reading,
    } = named(&given.label, given.reading.as_deref(), "label")?;
    crate::prompt::checked("body", &given.body).map_err(Refused::Bad)?;
    if crate::prompt::parse(&given.body).is_empty() {
        return Err(Refused::Bad("body: a set holds a prompt".to_owned()));
    }
    Ok((label, folded, reading, given.body.trim().to_owned()))
}

/// Keeps `given` as set `id` (a new one when there is none), at `now`.
fn keep(conn: &Connection, id: Option<i64>, given: &Given, now: i64) -> Result<Set> {
    let (label, folded, reading, body) = checked(given)?;
    let other: Option<i64> = conn
        .query_row(
            "SELECT id FROM main.prompt_sets WHERE folded = ?1",
            [&folded],
            |row| row.get(0),
        )
        .optional()?;
    if other.is_some_and(|other| Some(other) != id) {
        return Err(Refused::Conflict(format!(
            "label: another set is labelled {label}"
        )));
    }
    let tx = conn.unchecked_transaction()?;
    let category = given.category.as_str();
    let id = if let Some(id) = id {
        let changed = tx.execute(
            "UPDATE main.prompt_sets SET label = ?2, folded = ?3, reading = ?4, body = ?5, \
             category = ?6, updated = ?7 WHERE id = ?1",
            params![id, label, folded, reading, body, category, now],
        )?;
        if changed == 0 {
            return Err(Refused::NotFound(format!("there is no set {id}")));
        }
        tx.execute("DELETE FROM main.prompt_set_terms WHERE set_id = ?1", [id])?;
        id
    } else {
        tx.execute(
            "INSERT INTO main.prompt_sets (label, folded, reading, body, category, created, updated) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
            params![label, folded, reading, body, category, now],
        )?;
        tx.last_insert_rowid()
    };
    let terms = terms(&Named {
        name: label.clone(),
        folded: folded.clone(),
        reading: reading.clone(),
    });
    {
        let mut add = tx.prepare(
            "INSERT OR IGNORE INTO main.prompt_set_terms (term, set_id, field, place) \
             VALUES (?1, ?2, ?3, ?4)",
        )?;
        for term in terms {
            add.execute(params![term.text, id, term.field as u8, term.place as u8])?;
        }
    }
    tx.commit()?;
    one(conn, id)?.ok_or_else(|| Refused::Failed(format!("set {id} is gone")))
}

/// Keeps `given` as a new set at `now`.
///
/// # Errors
///
/// [`Refused::Bad`] when a label or a prompt is missing or the reading is not in kana, and
/// [`Refused::Conflict`] when another set has the label.
pub fn create(conn: &Connection, given: &Given, now: i64) -> Result<Set> {
    keep(conn, None, given, now)
}

/// Keeps `given` as set `id` at `now`.
///
/// # Errors
///
/// As [`create`], and [`Refused::NotFound`] when there is no such set.
pub fn update(conn: &Connection, id: i64, given: &Given, now: i64) -> Result<Set> {
    keep(conn, Some(id), given, now)
}

/// Removes set `id`.
///
/// # Errors
///
/// [`Refused::NotFound`] when there is no such set.
pub fn delete(conn: &Connection, id: i64) -> Result<()> {
    if conn.execute("DELETE FROM main.prompt_sets WHERE id = ?1", [id])? == 0 {
        return Err(Refused::NotFound(format!("there is no set {id}")));
    }
    Ok(())
}

/// The sets `typed` finds by their label or reading, as tags are found, each with whether it
/// was found whole (0), from the beginning of its label, a word of it or its reading (1), or
/// from inside (2): the best found first, then the last changed, at most `most`.
///
/// # Errors
///
/// When the database fails.
pub fn search(conn: &Connection, typed: &str, most: usize) -> Result<Vec<(u8, FoundSet)>> {
    let folded = fold(typed);
    if folded.is_empty() || most == 0 {
        return Ok(Vec::new());
    }
    let (arms, values) = ranked(&forms(&folded), "set_id", "main.prompt_set_terms", "");
    let mut found = conn.prepare(&format!(
        "SELECT s.id, s.label, s.reading, s.body, m.rank FROM \
         (SELECT set_id, min(rank) AS rank FROM ({arms}) GROUP BY set_id) m \
         JOIN main.prompt_sets s ON s.id = m.set_id \
         ORDER BY m.rank / 8, s.updated DESC, s.id DESC LIMIT {most}"
    ))?;
    let sets = found
        .query_map(params_from_iter(values), |row| {
            let rank: i64 = row.get("rank")?;
            Ok((
                u8::try_from(rank / 8).unwrap_or(u8::MAX),
                FoundSet {
                    kind: Candidate::Set,
                    id: row.get("id")?,
                    label: row.get("label")?,
                    reading: row.get("reading")?,
                    matched: if rank % 8 == Field::Reading as i64 {
                        "reading"
                    } else {
                        "label"
                    },
                    insert: row.get("body")?,
                },
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(sets)
}

/// The candidates of a completion of what was `typed`: a tag named so, the `sets` and the
/// `characters` found from a beginning, the `loras`, the other `tags`, then the sets and the
/// characters found inside, at most `most` sets and `most` characters, which push out no tag.
#[must_use]
pub fn merge(
    typed: &str,
    sets: Vec<(u8, FoundSet)>,
    characters: Vec<(u8, FoundCharacter)>,
    loras: Vec<FoundLora>,
    tags: Vec<Found>,
    most: usize,
) -> Vec<Suggestion> {
    let (first_sets, inside_sets): (Vec<_>, Vec<_>) = sets
        .into_iter()
        .take(most)
        .partition(|(tier, _)| *tier < INSIDE);
    let (first_characters, inside_characters): (Vec<_>, Vec<_>) = characters
        .into_iter()
        .take(most)
        .partition(|(tier, _)| *tier < INSIDE);
    let typed = fold(typed);
    let (exact, tags): (Vec<_>, Vec<_>) = tags
        .into_iter()
        .partition(|found| fold(&found.tag.name) == typed);
    exact
        .into_iter()
        .map(Suggestion::Tag)
        .chain(first_sets.into_iter().map(|(_, set)| Suggestion::Set(set)))
        .chain(
            first_characters
                .into_iter()
                .map(|(_, character)| Suggestion::Character(character)),
        )
        .chain(loras.into_iter().map(Suggestion::Lora))
        .chain(tags.into_iter().map(Suggestion::Tag))
        .chain(inside_sets.into_iter().map(|(_, set)| Suggestion::Set(set)))
        .chain(
            inside_characters
                .into_iter()
                .map(|(_, character)| Suggestion::Character(character)),
        )
        .collect()
}

/// The tier of what is found from inside.
const INSIDE: u8 = 2;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tags::lookup::{self, Tag};
    use crate::tags::restricted::Kind;

    fn given(label: &str, reading: Option<&str>, body: &str) -> Given {
        Given {
            label: label.into(),
            reading: reading.map(str::to_owned),
            body: body.into(),
            category: Category::Other,
        }
    }

    #[test]
    fn a_prompt_set_longer_than_its_bound_is_refused() {
        let conn = desk();
        let long = "a, ".repeat(crate::prompt::MOST);
        let Err(Refused::Bad(why)) = create(&conn, &given("Long", None, &long), 1) else {
            panic!("kept")
        };
        assert!(why.starts_with("body:"), "{why}");
    }

    fn desk() -> Connection {
        let conn = crate::db::memory();
        // no dictionary: the sets work without one
        lookup::attach(&conn, std::path::Path::new("missing.sqlite3"), false).unwrap();
        conn
    }

    #[test]
    fn a_set_is_kept_listed_changed_and_removed() {
        let conn = desk();
        let made = create(
            &conn,
            &given("  Seaside  ", Some("シーサイド"), "lighthouse, (ocean:1.2)"),
            10,
        )
        .unwrap();
        assert_eq!(
            made,
            Set {
                id: made.id,
                label: "Seaside".into(),
                reading: Some("しーさいど".into()),
                body: "lighthouse, (ocean:1.2)".into(),
                category: Category::Other,
                created: 10,
                updated: 10,
            }
        );
        let other = create(&conn, &given("いつもの背景", None, "sky, cloud"), 20).unwrap();
        let labels: Vec<String> = list(&conn, None)
            .unwrap()
            .into_iter()
            .map(|set| set.label)
            .collect();
        assert_eq!(
            labels,
            ["いつもの背景", "Seaside"],
            "the last changed first"
        );
        let changed = update(&conn, made.id, &given("Seaside", None, "lighthouse"), 30).unwrap();
        assert_eq!(
            (
                changed.reading,
                changed.body.as_str(),
                changed.created,
                changed.updated
            ),
            (None, "lighthouse", 10, 30)
        );
        delete(&conn, other.id).unwrap();
        assert_eq!(list(&conn, None).unwrap().len(), 1);
        assert!(matches!(delete(&conn, other.id), Err(Refused::NotFound(_))));
        assert!(matches!(
            update(&conn, other.id, &given("x", None, "y"), 40),
            Err(Refused::NotFound(_))
        ));
    }

    #[test]
    fn two_sets_have_no_label_that_reads_the_same() {
        let conn = desk();
        let first = create(&conn, &given("My set", None, "sky"), 1).unwrap();
        for same in ["my set", "MY SET", "my_set", " My  set"] {
            assert!(
                matches!(
                    create(&conn, &given(same, None, "sky"), 2),
                    Err(Refused::Conflict(_))
                ),
                "{same:?}"
            );
        }
        let second = create(&conn, &given("Other", None, "sky"), 3).unwrap();
        assert!(matches!(
            update(&conn, second.id, &given("my set", None, "sky"), 4),
            Err(Refused::Conflict(_))
        ));
        assert!(
            update(&conn, first.id, &given("MY SET", None, "cloud"), 5).is_ok(),
            "its own label"
        );
    }

    #[test]
    fn a_set_without_a_label_or_a_prompt_or_with_a_reading_not_in_kana_is_refused() {
        let conn = desk();
        for wrong in [
            given(" ", None, "sky"),
            given("Sky", None, "  "),
            given("Sky", None, " , \n"),
            given("Sky", Some("sora"), "sky"),
            given("Sky", Some("空"), "sky"),
        ] {
            assert!(
                matches!(create(&conn, &wrong, 1), Err(Refused::Bad(_))),
                "{wrong:?}"
            );
        }
        assert!(list(&conn, None).unwrap().is_empty());
        assert!(
            create(&conn, &given("Sky", Some("  "), "sky"), 1)
                .unwrap()
                .reading
                .is_none()
        );
    }

    fn found(conn: &Connection, typed: &str) -> Vec<(u8, String)> {
        search(conn, typed, MOST)
            .unwrap()
            .into_iter()
            .map(|(tier, set)| (tier, set.label))
            .collect()
    }

    #[test]
    fn a_set_is_found_by_its_label_and_reading_as_a_tag_is() {
        let conn = desk();
        create(
            &conn,
            &given("Seaside view", Some("うみべ"), "lighthouse, ocean"),
            1,
        )
        .unwrap();
        create(
            &conn,
            &given("いつもの背景", Some("いつものはいけい"), "sky, cloud"),
            2,
        )
        .unwrap();
        create(&conn, &given("ねこのへや", None, "cat, room"), 3).unwrap();
        assert_eq!(found(&conn, "sea"), [(1, "Seaside view".to_owned())]);
        assert_eq!(
            found(&conn, "view"),
            [(1, "Seaside view".to_owned())],
            "a word of it"
        );
        assert_eq!(
            found(&conn, "umibe"),
            [(0, "Seaside view".to_owned())],
            "its reading whole"
        );
        assert_eq!(found(&conn, "itsumo"), [(1, "いつもの背景".to_owned())]);
        assert_eq!(
            found(&conn, "背景"),
            [(2, "いつもの背景".to_owned())],
            "from inside"
        );
        assert_eq!(
            found(&conn, "neko"),
            [(1, "ねこのへや".to_owned())],
            "a label in kana reads as written"
        );
        assert_eq!(found(&conn, "ネコ"), [(1, "ねこのへや".to_owned())]);
        assert!(found(&conn, "zzz").is_empty());
        let (_, set) = &search(&conn, "umibe", 1).unwrap()[0];
        assert_eq!(
            (set.kind, set.matched, set.insert.as_str()),
            (Candidate::Set, "reading", "lighthouse, ocean")
        );
        assert_eq!(search(&conn, "sea", 1).unwrap()[0].1.matched, "label");
    }

    #[test]
    fn the_sets_found_alike_come_the_last_changed_first_and_no_more_than_asked() {
        let conn = desk();
        for n in 0..7 {
            create(&conn, &given(&format!("Sea {n}"), None, "ocean"), n).unwrap();
        }
        let labels: Vec<String> = search(&conn, "sea", 3)
            .unwrap()
            .into_iter()
            .map(|(_, set)| set.label)
            .collect();
        assert_eq!(labels, ["Sea 6", "Sea 5", "Sea 4"]);
    }

    #[test]
    fn a_changed_set_is_found_by_its_new_label_alone() {
        let conn = desk();
        let made = create(&conn, &given("Seaside", None, "ocean"), 1).unwrap();
        update(&conn, made.id, &given("Mountain", None, "hill"), 2).unwrap();
        assert!(found(&conn, "sea").is_empty());
        assert_eq!(found(&conn, "moun"), [(1, "Mountain".to_owned())]);
    }

    fn tag(name: &str) -> Found {
        Found {
            tag: Tag {
                kind: Candidate::Tag,
                name: name.into(),
                kind_of_tag: Kind::General,
                category: "scenery".into(),
                slot: "scenery:setting".into(),
                posts: 1,
                ja: None,
                reading: None,
                overridden: false,
            },
            matched: "name",
            insert: name.into(),
        }
    }

    fn set(label: &str) -> FoundSet {
        FoundSet {
            kind: Candidate::Set,
            id: 1,
            label: label.into(),
            reading: None,
            matched: "label",
            insert: "x".into(),
        }
    }

    fn names(suggestions: &[Suggestion]) -> Vec<&str> {
        suggestions
            .iter()
            .map(|suggestion| match suggestion {
                Suggestion::Tag(found) => found.tag.name.as_str(),
                Suggestion::Set(set) => set.label.as_str(),
                Suggestion::Lora(lora) => lora.name.as_str(),
                Suggestion::Character(character) => character.name.as_str(),
            })
            .collect()
    }

    fn character(name: &str) -> FoundCharacter {
        FoundCharacter {
            kind: Candidate::Character,
            id: 1,
            name: name.into(),
            reading: None,
            matched: "name",
            insert: "x".into(),
        }
    }

    #[test]
    fn the_characters_follow_the_sets_found_alike() {
        let sets = vec![(1, set("start")), (2, set("inside"))];
        let characters = vec![(1, character("Sample One")), (2, character("Two Sample"))];
        let merged = merge("sample", sets, characters, Vec::new(), vec![tag("a")], MOST);
        assert_eq!(
            names(&merged),
            ["start", "Sample One", "a", "inside", "Two Sample"]
        );
        assert_eq!(
            serde_json::to_value(&merged[1]).unwrap()["kind"],
            "character"
        );
    }

    #[test]
    fn the_loras_come_after_the_sets_found_from_a_beginning_and_before_the_tags() {
        let lora = FoundLora {
            kind: Candidate::Lora,
            id: 1,
            name: "sea_view".into(),
            title: "Sea View".into(),
            strength: 0.8,
            insert: "<lora:sea_view:0.8>".into(),
        };
        let sets = vec![(1, set("start")), (2, set("inside"))];
        let merged = merge("x", sets, Vec::new(), vec![lora], vec![tag("a")], MOST);
        assert_eq!(names(&merged), ["start", "sea_view", "a", "inside"]);
        assert_eq!(serde_json::to_value(&merged[1]).unwrap()["kind"], "lora");
    }

    #[test]
    fn a_tag_named_as_it_was_typed_comes_before_every_set() {
        let sets = vec![(0, set("night")), (1, set("nightfall"))];
        let tags = vec![tag("night_sky"), tag("night"), tag("nightgown")];
        let merged = merge(" Night ", sets, Vec::new(), Vec::new(), tags, MOST);
        assert_eq!(
            names(&merged),
            ["night", "night", "nightfall", "night_sky", "nightgown"]
        );
        assert_eq!(serde_json::to_value(&merged[0]).unwrap()["kind"], "tag");
        let merged = merge(
            "red hair",
            Vec::new(),
            Vec::new(),
            Vec::new(),
            vec![tag("red_hair")],
            MOST,
        );
        assert_eq!(names(&merged), ["red_hair"]);
    }

    #[test]
    fn the_sets_found_from_a_beginning_come_before_the_tags_and_the_others_after() {
        let sets = vec![(0, set("whole")), (1, set("start")), (2, set("inside"))];
        let merged = merge(
            "x",
            sets,
            Vec::new(),
            Vec::new(),
            vec![tag("a"), tag("b")],
            MOST,
        );
        assert_eq!(names(&merged), ["whole", "start", "a", "b", "inside"]);
    }

    #[test]
    fn sets_are_filtered_by_category_and_keep_updated_category() {
        let conn = desk();
        let comp = create(
            &conn,
            &Given {
                label: "Bust".into(),
                reading: None,
                body: "upper body".into(),
                category: Category::Composition,
            },
            1,
        )
        .unwrap();
        let pose = create(
            &conn,
            &Given {
                label: "Sit".into(),
                reading: None,
                body: "sitting".into(),
                category: Category::Pose,
            },
            2,
        )
        .unwrap();
        assert_eq!(comp.category, Category::Composition);
        assert_eq!(
            list(&conn, Some(Category::Composition))
                .unwrap()
                .iter()
                .map(|s| s.id)
                .collect::<Vec<_>>(),
            [comp.id]
        );
        assert_eq!(
            list(&conn, Some(Category::Pose))
                .unwrap()
                .iter()
                .map(|s| s.id)
                .collect::<Vec<_>>(),
            [pose.id]
        );
        assert!(list(&conn, Some(Category::Style)).unwrap().is_empty());

        let moved = update(
            &conn,
            pose.id,
            &Given {
                label: "Sit".into(),
                reading: None,
                body: "sitting".into(),
                category: Category::Style,
            },
            3,
        )
        .unwrap();
        assert_eq!(moved.category, Category::Style);
        assert!(list(&conn, Some(Category::Pose)).unwrap().is_empty());
        assert_eq!(list(&conn, Some(Category::Style)).unwrap().len(), 1);
    }

    #[test]
    fn no_more_sets_than_allowed_join_and_no_tag_is_pushed_out() {
        let sets: Vec<(u8, FoundSet)> = (0..4)
            .map(|n| (u8::from(n > 1) + 1, set(&format!("s{n}"))))
            .collect();
        let merged = merge(
            "x",
            sets,
            Vec::new(),
            Vec::new(),
            vec![tag("a"), tag("b"), tag("c")],
            3,
        );
        assert_eq!(names(&merged), ["s0", "s1", "a", "b", "c", "s2"]);
        let json = serde_json::to_value(&merged).unwrap();
        assert_eq!(json[0]["kind"], "set");
        assert_eq!(json[2]["kind"], "tag");
    }
}
