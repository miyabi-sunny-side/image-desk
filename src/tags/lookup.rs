//! Reading the dictionary, attached as `dict` to a connection to the database of the desk,
//! together with the user's overrides there. Every read goes through the views
//! [`restricted::views`] makes (`dict_tags`, `dict_terms`) and the view `entries` built on
//! them, which puts the overrides over the dictionary and adds the user's own tags.
use rusqlite::{Connection, OptionalExtension, Row, params_from_iter, types::Value};
use serde::Serialize;
use std::{collections::HashMap, path::Path};

use super::dictionary::{self, Field, Place, SCHEMA};
use super::pins::FORMAT;
use super::restricted::{self, Kind};
use super::sources::UNCLASSIFIED;
use super::text::{compact, fold, hiragana, is_kana, kana};
use crate::prompt::Known;

/// Why something asked of the dictionary was not done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// What was asked is not of the form it takes.
    Bad(String),
    /// There is no such tag.
    NotFound(String),
    /// It cannot be done while the dictionary is being made.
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

/// The dictionary that is attached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Installed {
    /// The version of the pins it was made from.
    pub version: String,
    /// When it was made: Unix time in milliseconds.
    pub built: i64,
}

/// What a candidate is: a tag. Others (prompt sets, the history) may join the tags later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Candidate {
    Tag,
    /// A prompt set of the user's.
    Set,
    /// A LoRA installed for the family of the model chosen.
    Lora,
    /// A character of the user's.
    Character,
}

/// A tag as a search, a list and an entry show it: with the user's overrides over the
/// dictionary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Tag {
    pub kind: Candidate,
    pub name: String,
    #[serde(rename = "type")]
    pub kind_of_tag: Kind,
    pub category: String,
    pub slot: String,
    pub posts: i64,
    pub ja: Option<String>,
    pub reading: Option<String>,
    /// The user's overrides are over it.
    pub overridden: bool,
}

/// A tag found by a search, and what of it was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Found {
    #[serde(flatten)]
    pub tag: Tag,
    /// `name`, `alias`, `ja` or `reading`.
    pub matched: &'static str,
    /// What a prompt is written with when the candidate is chosen.
    pub insert: String,
}

/// The Japanese name, reading and slot of a tag, each where it is given.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Values {
    pub ja: Option<String>,
    pub reading: Option<String>,
    pub slot: Option<String>,
}

/// A tag with all that is known of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Detail {
    #[serde(flatten)]
    pub tag: Tag,
    pub aliases: Vec<String>,
    /// Its other Japanese names.
    pub ja_more: Vec<String>,
    /// What the dictionary says, for a tag it has.
    pub dictionary: Option<Values>,
    /// What the user said.
    #[serde(rename = "override")]
    pub own: Option<Values>,
}

/// A slot of the tree of categories, and how many tags it holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Slot {
    pub id: String,
    pub count: i64,
}

/// A category, its slots and how many tags they hold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Category {
    pub id: String,
    pub count: i64,
    pub slots: Vec<Slot>,
}

/// What a list holds: the tags of a slot, or of every slot of a category.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Of {
    Slot(String),
    Category(String),
}

/// Attaches the dictionary at `path` as `dict`, or an empty one when there is none there or it
/// is of another form, and makes the views the reads go through, without the hidden tags unless
/// the restricted categories are `on`. Answers with the dictionary attached, if any.
///
/// # Errors
///
/// When the database fails.
pub fn attach(conn: &Connection, path: &Path, on: bool) -> Result<Option<Installed>> {
    detach(conn)?;
    let mut installed = None;
    if let (true, Some(file)) = (path.is_file(), path.to_str()) {
        let attached = conn
            .execute("ATTACH DATABASE ?1 AS dict", [file])
            .map_err(Refused::from)
            .and_then(|_| made(conn));
        match attached {
            Ok(Some(found)) => installed = Some(found),
            Ok(None) => {
                tracing::warn!(path = %path.display(), "the tag dictionary is of another form: fetch it again");
                detach(conn)?;
            }
            Err(error) => {
                tracing::warn!(path = %path.display(), ?error, "the tag dictionary cannot be read: fetch it again");
                detach(conn)?;
            }
        }
    }
    if installed.is_none() {
        conn.execute("ATTACH DATABASE ':memory:' AS dict", [])?;
        conn.execute_batch(
            &SCHEMA
                .replace("CREATE TABLE ", "CREATE TABLE dict.")
                .replace("CREATE INDEX ", "CREATE INDEX dict."),
        )?;
    }
    conn.execute_batch(&restricted::views(on))?;
    conn.execute_batch(&entries_view())?;
    refresh(conn)?;
    Ok(installed)
}

/// What made the attached dictionary, when it is of the form this build reads.
fn made(conn: &Connection) -> Result<Option<Installed>> {
    let meta = |key: &str| {
        conn.query_row("SELECT value FROM dict.meta WHERE key = ?1", [key], |row| {
            row.get::<_, String>(0)
        })
        .optional()
    };
    if meta("format")? != Some(FORMAT.to_string()) {
        return Ok(None);
    }
    let (Some(version), Some(built)) = (meta("version")?, meta("built")?) else {
        return Ok(None);
    };
    Ok(Some(Installed {
        version,
        built: built.parse().unwrap_or_default(),
    }))
}

/// The view of the tags as they are shown: those of the dictionary shown, with the user's
/// overrides over them, and the user's own tags, which the dictionary does not have (shown or
/// hidden).
fn entries_view() -> String {
    format!(
        "DROP VIEW IF EXISTS temp.entries;
         CREATE TEMP VIEW entries AS
         SELECT t.name AS name, t.type AS type, coalesce(o.slot, t.slot) AS slot,
                t.posts AS posts, t.aliases AS aliases, coalesce(o.ja, t.ja) AS ja,
                t.ja_more AS ja_more,
                CASE WHEN o.reading IS NOT NULL THEN o.reading
                     WHEN o.ja IS NOT NULL THEN o.ja_reading
                     ELSE t.reading END AS reading,
                o.name IS NOT NULL AS overridden, o.updated AS updated, 1 AS listed,
                t.ja AS dict_ja, t.reading AS dict_reading, t.slot AS dict_slot,
                o.ja AS own_ja, o.reading AS own_reading, o.slot AS own_slot
         FROM dict_tags t LEFT JOIN main.tag_overrides o ON o.name = t.name
         UNION ALL
         SELECT o.name, 'custom', coalesce(o.slot, '{UNCLASSIFIED}'), 0, '[]', o.ja, '[]',
                coalesce(o.reading, o.ja_reading), 1, o.updated, 0, NULL, NULL, NULL, o.ja,
                o.reading, o.slot
         FROM main.tag_overrides o
         WHERE NOT EXISTS (SELECT 1 FROM dict.tags d WHERE d.name = o.name);"
    )
}

/// Notes which terms of the dictionary the overrides make stale: the Japanese name of a tag
/// whose name the user gave, and the reading of one whose name or reading the user gave.
fn refresh(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS stale (
             tag INTEGER NOT NULL, field INTEGER NOT NULL, PRIMARY KEY (tag, field)
         ) WITHOUT ROWID;
         DELETE FROM temp.stale;
         INSERT OR IGNORE INTO temp.stale (tag, field)
             SELECT d.id, 2 FROM main.tag_overrides o JOIN dict.tags d ON d.name = o.name
             WHERE o.ja IS NOT NULL;
         INSERT OR IGNORE INTO temp.stale (tag, field)
             SELECT d.id, 3 FROM main.tag_overrides o JOIN dict.tags d ON d.name = o.name
             WHERE o.ja IS NOT NULL OR o.reading IS NOT NULL;",
    )?;
    Ok(())
}

/// What `written`, an item of a prompt, is to the dictionary shown: the tag it is the name of,
/// in the dictionary or among the user's own, or else the tag it is an alias of, the most used.
/// An alias does not make a tag of what was written: it is told so that the page can offer the
/// tag.
///
/// # Errors
///
/// When the database fails.
pub fn resolve(conn: &Connection, written: &str) -> Result<Option<Known>> {
    let folded = fold(written);
    if folded.is_empty() {
        return Ok(None);
    }
    let named = |row: &Row| -> rusqlite::Result<(String, String, u8)> {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?))
    };
    let in_dictionary = conn
        .prepare_cached(&format!(
            "SELECT t.name, t.type, m.field FROM dict_terms m JOIN dict.tags t ON t.id = m.tag \
             WHERE m.term = ?1 AND m.field IN ({name}, {alias}) AND m.place = {start} \
             ORDER BY m.field, m.posts DESC LIMIT 1",
            name = Field::Name as u8,
            alias = Field::Alias as u8,
            start = Place::Start as u8,
        ))?
        .query_row([&folded], named)
        .optional()?;
    let alias = match in_dictionary {
        Some((name, kind, field)) if field == Field::Name as u8 => {
            return Ok(Some(Known::Tag(name, kind_of(kind)?)));
        }
        Some((name, ..)) => Some(name),
        None => None,
    };
    let own = conn
        .prepare_cached(&format!(
            "SELECT e.name, e.type, o.field FROM main.tag_override_terms o \
             JOIN entries e ON e.name = o.name \
             WHERE o.term = ?1 AND o.field = {name} AND o.place = {start} LIMIT 1",
            name = Field::Name as u8,
            start = Place::Start as u8,
        ))?
        .query_row([&folded], named)
        .optional()?;
    Ok(match own {
        Some((name, kind, _)) => Some(Known::Tag(name, kind_of(kind)?)),
        None => alias.map(Known::Alias),
    })
}

/// The type a tag is kept as.
fn kind_of(kind: String) -> Result<Kind> {
    serde_json::from_value(serde_json::Value::String(kind))
        .map_err(|error| Refused::Failed(error.to_string()))
}

/// Lets go of the dictionary, so that its file can be replaced.
///
/// # Errors
///
/// When the database fails.
pub fn detach(conn: &Connection) -> Result<()> {
    // statements kept prepared would hold on to the dictionary
    conn.flush_prepared_statement_cache();
    conn.execute_batch(
        "DROP VIEW IF EXISTS temp.entries;
         DROP VIEW IF EXISTS temp.dict_tags;
         DROP VIEW IF EXISTS temp.dict_terms;",
    )?;
    let attached: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM pragma_database_list WHERE name = 'dict')",
        [],
        |row| row.get(0),
    )?;
    if attached {
        conn.execute("DETACH DATABASE dict", [])?;
    }
    Ok(())
}

/// The tags `typed` finds, at most `limit`: those found whole first, then those found from
/// their beginning or a word, then those found inside a Japanese name, each the most used first.
/// Romaji is looked up as the kana it reads as, and as English.
///
/// # Errors
///
/// When the database fails.
pub fn search(conn: &Connection, typed: &str, limit: usize) -> Result<Vec<Found>> {
    let folded = fold(typed);
    if folded.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    let forms = forms(&folded);
    let stale: bool = conn.query_row("SELECT EXISTS (SELECT 1 FROM temp.stale)", [], |row| {
        row.get(0)
    })?;
    let fresh = if stale {
        " AND NOT EXISTS (SELECT 1 FROM temp.stale s \
         WHERE s.tag = dict_terms.tag AND s.field = dict_terms.field)"
    } else {
        ""
    };
    // the tags of the dictionary found, the best first
    let (arms, values) = ranked(&forms, "tag, posts", "dict_terms", fresh);
    let mut found = conn.prepare(&format!(
        "SELECT tag, min(rank) AS rank, max(posts * CASE rank / 8 WHEN 0 THEN {WHOLE} \
         WHEN 1 THEN {BEGINNING} ELSE {INSIDE} END) AS score FROM ({arms}) GROUP BY tag \
         ORDER BY score DESC, tag LIMIT {limit}"
    ))?;
    let ids: Vec<(i64, i64)> = found
        .query_map(params_from_iter(values), |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut ranks: HashMap<String, i64> = HashMap::new();
    if !ids.is_empty() {
        let mut naming = conn.prepare(&format!(
            "SELECT id, name FROM dict.tags WHERE id IN ({})",
            marks(ids.len())
        ))?;
        let names: HashMap<i64, String> = naming
            .query_map(params_from_iter(ids.iter().map(|(id, _)| id)), |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        for (id, rank) in ids {
            if let Some(name) = names.get(&id) {
                ranks.insert(name.clone(), rank);
            }
        }
    }
    // and those of the user's own words
    let (arms, values) = ranked(&forms, "name", "main.tag_override_terms", "");
    let mut own = conn.prepare(&format!(
        "SELECT name, min(rank) FROM ({arms}) GROUP BY name"
    ))?;
    let owned = own.query_map(params_from_iter(values), |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })?;
    for owned in owned {
        let (name, rank) = owned?;
        let best = ranks.entry(name).or_insert(rank);
        *best = (*best).min(rank);
    }
    if ranks.is_empty() {
        return Ok(Vec::new());
    }
    let names: Vec<&String> = ranks.keys().collect();
    let mut shown = conn.prepare(&format!(
        "SELECT {TAG} FROM entries WHERE name IN ({})",
        marks(names.len())
    ))?;
    let mut tags: Vec<(i64, i64, Tag)> = shown
        .query_map(params_from_iter(names), |row| {
            let tag = tag(row)?;
            let rank = ranks.get(&tag.name).copied().unwrap_or(i64::MAX);
            Ok((score(rank, &tag), rank, tag))
        })?
        .collect::<rusqlite::Result<_>>()?;
    tags.sort_by(|(one_score, _, one), (other_score, _, other)| {
        other_score
            .cmp(one_score)
            .then_with(|| one.name.cmp(&other.name))
    });
    tags.truncate(limit);
    Ok(tags
        .into_iter()
        .map(|(_, rank, tag)| Found {
            insert: written(&tag.name),
            tag,
            matched: matched(rank % 8),
        })
        .collect())
}

/// What a prompt is written with for the tag `name`: its words, with the escapes they need.
#[must_use]
pub fn written(name: &str) -> String {
    crate::prompt::quote(&name.replace('_', " "))
}

/// What a post of a tag found whole, from its beginning or a word, or from inside counts for.
const WHOLE: i64 = 100;
const BEGINNING: i64 = 10;
const INSIDE: i64 = 1;

/// How many posts the user's own tag counts as having: as many as a well-used tag.
const OWN_POSTS: i64 = 100_000;

/// How far up a tag found as `rank` says comes: its posts, the more for how well it was found.
fn score(rank: i64, tag: &Tag) -> i64 {
    let weight = match rank / 8 {
        0 => WHOLE,
        1 => BEGINNING,
        _ => INSIDE,
    };
    let posts = if tag.kind_of_tag == Kind::Custom {
        OWN_POSTS
    } else {
        tag.posts
    };
    posts.saturating_mul(weight)
}

/// The forms `folded` is looked up in, each with whether a term equal to it is found whole:
/// as it is, without the separators of words, and the kana it reads as when it is romaji.
pub(super) fn forms(folded: &str) -> Vec<(String, bool)> {
    let mut forms: Vec<(String, bool)> = Vec::new();
    let mut add = |form: String, whole: bool| {
        if form.is_empty() {
            return;
        }
        match forms.iter_mut().find(|(known, _)| *known == form) {
            Some((_, known)) => *known |= whole,
            None => forms.push((form, whole)),
        }
    };
    add(folded.to_owned(), true);
    add(compact(folded), true);
    if let Some(read) = kana(folded) {
        // what is left at the end has been read in several ways: none of them is whole
        let whole = read.len() == 1;
        for form in read {
            add(form, whole);
        }
    }
    forms
}

/// A query of the terms of `table` beginning with each of `forms`, which answers `columns`
/// and the rank of each term found: whether it is found whole (0), from its beginning or a word
/// (1) or from inside (2), times 8, and what it was made from. `fresh` leaves out more terms.
pub(super) fn ranked(
    forms: &[(String, bool)],
    columns: &str,
    table: &str,
    fresh: &str,
) -> (String, Vec<Value>) {
    let mut values = Vec::new();
    let mut arms = Vec::new();
    for (form, whole) in forms {
        let at = values.len();
        values.push(Value::Text(form.clone()));
        values.push(Value::Text(format!("{form}\u{10ffff}")));
        values.push(if *whole {
            Value::Text(form.clone())
        } else {
            Value::Null
        });
        let (from, to, equal) = (at + 1, at + 2, at + 3);
        arms.push(format!(
            "SELECT {columns}, CASE WHEN place = {start} AND term = ?{equal} THEN 0 \
             WHEN place < {inside} THEN 1 ELSE 2 END * 8 + field AS rank \
             FROM {table} WHERE term >= ?{from} AND term < ?{to}{fresh}",
            start = Place::Start as u8,
            inside = Place::Inside as u8,
        ));
    }
    (arms.join(" UNION ALL "), values)
}

/// `count` parameters, for `IN (...)`.
fn marks(count: usize) -> String {
    vec!["?"; count].join(", ")
}

/// The name of what a term of `field` was made from.
fn matched(field: i64) -> &'static str {
    match field {
        f if f == Field::Name as i64 => "name",
        f if f == Field::Alias as i64 => "alias",
        f if f == Field::Reading as i64 => "reading",
        _ => "ja",
    }
}

/// The columns of `entries` [`tag`] reads.
const TAG: &str = "name, type, slot, posts, ja, reading, overridden";

/// A tag of `entries`.
fn tag(row: &Row) -> rusqlite::Result<Tag> {
    let slot: String = row.get("slot")?;
    let kind: String = row.get("type")?;
    let kind_of_tag = serde_json::from_value(serde_json::Value::String(kind)).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
    })?;
    Ok(Tag {
        kind: Candidate::Tag,
        name: row.get("name")?,
        kind_of_tag,
        category: category(&slot).to_owned(),
        slot,
        posts: row.get("posts")?,
        ja: row.get("ja")?,
        reading: row.get("reading")?,
        overridden: row.get("overridden")?,
    })
}

/// The category of `slot`: what comes before its colon.
fn category(slot: &str) -> &str {
    slot.split_once(':').map_or(slot, |(category, _)| category)
}

/// The categories and their slots, with how many tags each holds: those of `order` first.
///
/// # Errors
///
/// When the database fails.
pub fn categories(conn: &Connection, order: &[String]) -> Result<Vec<Category>> {
    let mut counted =
        conn.prepare("SELECT slot, count(*) FROM entries GROUP BY slot ORDER BY slot")?;
    let slots = counted.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })?;
    let mut tree: Vec<Category> = Vec::new();
    for slot in slots {
        let (id, count) = slot?;
        let of = category(&id).to_owned();
        let at = if let Some(at) = tree.iter().position(|category| category.id == of) {
            at
        } else {
            tree.push(Category {
                id: of,
                count: 0,
                slots: Vec::new(),
            });
            tree.len() - 1
        };
        tree[at].count += count;
        tree[at].slots.push(Slot { id, count });
    }
    let place = |id: &str| {
        order
            .iter()
            .position(|known| known == id)
            .unwrap_or(order.len())
    };
    tree.sort_by(|one, other| {
        place(&one.id)
            .cmp(&place(&other.id))
            .then_with(|| one.id.cmp(&other.id))
    });
    Ok(tree)
}

/// The tags of `of`, the most used first, from the `offset`th on, at most `limit`, and how many
/// it holds in all. What is `typed` narrows them to those whose name, Japanese name or reading
/// holds a form it reads as (romaji as kana too), as a search folds it.
///
/// # Errors
///
/// When the database fails.
pub fn list(
    conn: &Connection,
    of: &Of,
    typed: &str,
    offset: u32,
    limit: u32,
) -> Result<(Vec<Tag>, i64)> {
    let (mut condition, mut values) = match of {
        Of::Slot(slot) => ("slot = ?".to_owned(), vec![slot.clone()]),
        // the slots after `category:` and before `category;`
        Of::Category(category) => (
            "slot >= ? AND slot < ?".to_owned(),
            vec![format!("{category}:"), format!("{category};")],
        ),
    };
    let folded = fold(typed);
    if !folded.is_empty() {
        let held: Vec<String> = forms(&folded)
            .into_iter()
            .map(|(form, _)| {
                values.extend([form.clone(), form.clone(), form]);
                "instr(name, ?) > 0 OR instr(coalesce(ja, ''), ?) > 0 \
                 OR instr(coalesce(reading, ''), ?) > 0"
                    .to_owned()
            })
            .collect();
        condition = format!("{condition} AND ({})", held.join(" OR "));
    }
    let mut listed = conn.prepare(&format!(
        "SELECT {TAG} FROM entries WHERE {condition} ORDER BY posts DESC, name \
         LIMIT {limit} OFFSET {offset}"
    ))?;
    let tags = listed
        .query_map(params_from_iter(&values), tag)?
        .collect::<rusqlite::Result<_>>()?;
    let total = conn.query_row(
        &format!("SELECT count(*) FROM entries WHERE {condition}"),
        params_from_iter(&values),
        |row| row.get(0),
    )?;
    Ok((tags, total))
}

/// The tag `name`, if it is there and shown.
///
/// # Errors
///
/// When the database fails.
pub fn entry(conn: &Connection, name: &str) -> Result<Option<Detail>> {
    let detail = conn
        .query_row(
            &format!(
                "SELECT {TAG}, aliases, ja_more, listed, dict_ja, dict_reading, dict_slot, \
                 own_ja, own_reading, own_slot FROM entries WHERE name = ?1"
            ),
            [name],
            |row| {
                let list = |column: &str| -> rusqlite::Result<Vec<String>> {
                    let text: String = row.get(column)?;
                    Ok(serde_json::from_str(&text).unwrap_or_default())
                };
                let tag = tag(row)?;
                let dictionary = if row.get("listed")? {
                    Some(Values {
                        ja: row.get("dict_ja")?,
                        reading: row.get("dict_reading")?,
                        slot: row.get("dict_slot")?,
                    })
                } else {
                    None
                };
                let own = if tag.overridden {
                    Some(Values {
                        ja: row.get("own_ja")?,
                        reading: row.get("own_reading")?,
                        slot: row.get("own_slot")?,
                    })
                } else {
                    None
                };
                Ok(Detail {
                    aliases: list("aliases")?,
                    ja_more: list("ja_more")?,
                    tag,
                    dictionary,
                    own,
                })
            },
        )
        .optional()?;
    Ok(detail)
}

/// The tags the user has overrides of, the last changed first.
///
/// # Errors
///
/// When the database fails.
pub fn overrides(conn: &Connection) -> Result<Vec<Detail>> {
    let mut overridden =
        conn.prepare("SELECT name FROM main.tag_overrides ORDER BY updated DESC, name")?;
    let names: Vec<String> = overridden
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut details = Vec::with_capacity(names.len());
    for name in names {
        // one of a tag hidden is not told
        details.extend(entry(conn, &name)?);
    }
    Ok(details)
}

/// Whether the dictionary has the tag `name` and it is hidden.
fn hidden(conn: &Connection, name: &str) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM dict.tags WHERE name = ?1) \
         AND NOT EXISTS (SELECT 1 FROM dict_tags WHERE name = ?1)",
        [name],
        |row| row.get(0),
    )?)
}

/// `text` trimmed, or nothing when nothing is left.
fn given(text: Option<&String>) -> Option<String> {
    text.map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// Whether `slot` is of the form `category:subcategory`, each of lowercase letters, digits and
/// underscores.
fn is_slot(slot: &str) -> bool {
    let word = |word: &str| {
        !word.is_empty()
            && word
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    };
    slot.split_once(':')
        .is_some_and(|(category, sub)| word(category) && word(sub))
}

/// Keeps `given` as the user's own for the tag `name`, at `now`, over what was kept before, and
/// answers with the tag. A tag the dictionary does not have becomes the user's own.
///
/// # Errors
///
/// [`Refused::Bad`] when nothing is given or what is given is not of its form, and
/// [`Refused::NotFound`] when the tag is hidden.
pub fn set_override(conn: &Connection, name: &str, values: &Values, now: i64) -> Result<Detail> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Refused::Bad("name: a tag has a name".to_owned()));
    }
    let ja = given(values.ja.as_ref());
    let reading = match given(values.reading.as_ref()) {
        Some(reading) if reading.chars().all(is_kana) => Some(hiragana(&reading)),
        Some(_) => return Err(Refused::Bad("reading: write it in kana".to_owned())),
        None => None,
    };
    let slot = given(values.slot.as_ref());
    if slot.as_deref().is_some_and(|slot| !is_slot(slot)) {
        return Err(Refused::Bad(
            "slot: write it as category:subcategory, in lowercase".to_owned(),
        ));
    }
    if ja.is_none() && reading.is_none() && slot.is_none() {
        return Err(Refused::Bad(
            "give a Japanese name, a reading or a slot".to_owned(),
        ));
    }
    if hidden(conn, name)? {
        return Err(Refused::NotFound(format!("there is no tag {name}")));
    }
    // a Japanese name in kana is its own reading
    let ja_reading = ja
        .as_deref()
        .filter(|ja| ja.chars().all(is_kana))
        .map(hiragana);
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO main.tag_overrides (name, ja, reading, slot, ja_reading, updated) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6) ON CONFLICT (name) DO UPDATE SET ja = excluded.ja, \
         reading = excluded.reading, slot = excluded.slot, ja_reading = excluded.ja_reading, \
         updated = excluded.updated",
        rusqlite::params![name, ja, reading, slot, ja_reading, now],
    )?;
    tx.execute(
        "DELETE FROM main.tag_override_terms WHERE name = ?1",
        [name],
    )?;
    let readings: Vec<String> = reading.iter().chain(&ja_reading).take(1).cloned().collect();
    let made = dictionary::terms(name, &[], ja.as_deref(), &[], &readings);
    {
        let mut add = tx.prepare(
            "INSERT OR IGNORE INTO main.tag_override_terms (term, name, field, place) \
             VALUES (?1, ?2, ?3, ?4)",
        )?;
        for term in made {
            add.execute(rusqlite::params![
                term.text,
                name,
                term.field as u8,
                term.place as u8
            ])?;
        }
    }
    refresh(&tx)?;
    tx.commit()?;
    entry(conn, name)?.ok_or_else(|| Refused::Failed(format!("the tag {name} is gone")))
}

/// Lets go of the user's own for the tag `name`.
///
/// # Errors
///
/// [`Refused::NotFound`] when there is none, or the tag is hidden.
pub fn delete_override(conn: &Connection, name: &str) -> Result<()> {
    let name = name.trim();
    if hidden(conn, name)?
        || conn.execute("DELETE FROM main.tag_overrides WHERE name = ?1", [name])? == 0
    {
        return Err(Refused::NotFound(format!("there is no override of {name}")));
    }
    refresh(conn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tags::sources::Entry;
    use std::sync::atomic::AtomicBool;

    fn tag(
        name: &str,
        kind: Kind,
        slot: &str,
        posts: i64,
        ja: Option<&str>,
        readings: &[&str],
    ) -> Entry {
        Entry {
            name: name.into(),
            kind,
            slot: slot.into(),
            posts,
            aliases: Vec::new(),
            ja: ja.map(str::to_owned),
            ja_more: Vec::new(),
            readings: readings
                .iter()
                .map(|reading| (*reading).to_owned())
                .collect(),
            hidden: false,
        }
    }

    /// A small dictionary of harmless words; `sample_restricted` is hidden.
    fn entries() -> Vec<Entry> {
        let general = Kind::General;
        let mut red_hair = tag(
            "red_hair",
            general,
            "appearance:hair",
            700,
            Some("赤髪"),
            &["あかかみ", "あかがみ"],
        );
        red_hair.aliases = vec!["redhead".into()];
        let mut cat = tag("cat", general, "creature:animal", 80, Some("猫"), &["ねこ"]);
        cat.ja_more = vec!["ネコ".into()];
        let mut kept = tag(
            "sample_restricted",
            general,
            "pose:posture",
            999,
            Some("見本"),
            &["みほん"],
        );
        kept.hidden = true;
        let mut entries = vec![
            tag(
                "long_hair",
                general,
                "appearance:hair",
                900,
                Some("ロングヘア"),
                &["ろんぐへあ"],
            ),
            red_hair,
            tag(
                "red_eyes",
                general,
                "appearance:eyes",
                600,
                Some("赤目"),
                &["あかめ"],
            ),
            tag(
                "shirt",
                general,
                "clothing:top",
                400,
                Some("シャツ"),
                &["しゃつ"],
            ),
            tag(
                "cat_ears",
                general,
                "appearance:anatomy",
                300,
                Some("猫耳"),
                &["ねこみみ"],
            ),
            tag(
                "t-shirt",
                general,
                "clothing:top",
                100,
                Some("Tシャツ"),
                &["しゃつ"],
            ),
            cat,
            tag(
                "lighthouse",
                general,
                "scenery:setting",
                50,
                Some("灯台"),
                &["とうだい"],
            ),
            tag(
                "akashi_sample",
                Kind::Character,
                "other:character",
                30,
                None,
                &[],
            ),
            tag(
                "tsukimi",
                general,
                "scenery:atmosphere",
                10,
                Some("月見"),
                &["つきみ"],
            ),
            tag(
                "red_theme",
                general,
                "other:style",
                2,
                Some("赤"),
                &["あか"],
            ),
            kept,
        ];
        entries.sort_by_key(|entry| std::cmp::Reverse(entry.posts));
        entries
    }

    /// The desk's database with the small dictionary attached, the restricted categories `on`
    /// or off.
    fn desk(on: bool) -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(dictionary::FILE);
        dictionary::write(
            &path,
            &entries(),
            "v1",
            1,
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
        let conn = crate::db::memory();
        let installed = attach(&conn, &path, on)
            .unwrap()
            .expect("the dictionary is attached");
        assert_eq!(installed.version, "v1");
        (dir, conn)
    }

    fn names(found: &[Found]) -> Vec<&str> {
        found.iter().map(|found| found.tag.name.as_str()).collect()
    }

    fn searched(conn: &Connection, typed: &str) -> Vec<String> {
        names(&search(conn, typed, 20).unwrap())
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn romaji_finds_the_reading_the_most_used_first_before_english_less_used() {
        let (_dir, conn) = desk(false);
        assert_eq!(
            searched(&conn, "aka"),
            ["red_hair", "red_eyes", "akashi_sample", "red_theme"]
        );
        let found = search(&conn, "aka", 1).unwrap();
        assert_eq!(found[0].matched, "reading");
        assert_eq!(found[0].tag.ja.as_deref(), Some("赤髪"));
        assert_eq!(found[0].tag.reading.as_deref(), Some("あかかみ"));
    }

    #[test]
    fn romaji_typed_halfway_or_spelt_either_way_finds_the_same() {
        let (_dir, conn) = desk(false);
        assert_eq!(searched(&conn, "akag"), ["red_hair"], "the voiced reading");
        assert_eq!(searched(&conn, "tsuki"), ["tsukimi"]);
        assert_eq!(searched(&conn, "tuki"), ["tsukimi"]);
        assert_eq!(searched(&conn, "sha"), ["shirt", "t-shirt"]);
        assert_eq!(searched(&conn, "sya"), ["shirt", "t-shirt"]);
        assert_eq!(searched(&conn, "rongu"), ["long_hair"]);
    }

    #[test]
    fn kana_of_either_kind_finds_the_reading_and_the_japanese_name() {
        let (_dir, conn) = desk(false);
        assert_eq!(
            searched(&conn, "あか"),
            ["red_hair", "red_eyes", "red_theme"]
        );
        assert_eq!(
            searched(&conn, "アカ"),
            ["red_hair", "red_eyes", "red_theme"]
        );
        assert_eq!(searched(&conn, "ろんぐ"), ["long_hair"]);
    }

    #[test]
    fn what_is_found_whole_counts_as_used_ten_times_as_much() {
        let (_dir, conn) = desk(false);
        // 80 posts found whole against 300 found from the beginning
        assert_eq!(searched(&conn, "neko"), ["cat", "cat_ears"]);
        assert_eq!(searched(&conn, "cat"), ["cat", "cat_ears"]);
        assert_eq!(search(&conn, "ねこ", 1).unwrap()[0].matched, "reading");
        // 2 posts found whole against 30 from the beginning of a word, and 600
        let found = searched(&conn, "aka");
        assert_eq!(found.last().map(String::as_str), Some("red_theme"));
        assert_eq!(searched(&conn, "赤"), ["red_hair", "red_eyes", "red_theme"]);
    }

    #[test]
    fn what_is_found_inside_counts_as_used_a_tenth_as_much() {
        let mut entries = entries();
        entries.push(tag(
            "hair_sample",
            Kind::General,
            "appearance:hair",
            80,
            Some("髪見本"),
            &[],
        ));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(dictionary::FILE);
        dictionary::write(&path, &entries, "v1", 1, &AtomicBool::new(false), |_, _| {}).unwrap();
        let conn = crate::db::memory();
        attach(&conn, &path, false).unwrap();
        // 80 from the beginning against 700 from inside
        assert_eq!(searched(&conn, "髪"), ["hair_sample", "red_hair"]);
    }

    #[test]
    fn the_users_own_tag_counts_as_a_well_used_one() {
        let (_dir, conn) = desk(false);
        let own = values(Some("赤い灯"), Some("あかいとう"), None);
        set_override(&conn, "akai_lantern", &own, 5).unwrap();
        assert_eq!(searched(&conn, "akai")[0], "akai_lantern");
        assert_eq!(searched(&conn, "aka")[0], "akai_lantern");
    }

    #[test]
    fn kanji_finds_a_japanese_name_from_its_beginning_before_from_inside() {
        let (_dir, conn) = desk(false);
        assert_eq!(searched(&conn, "赤目"), ["red_eyes"]);
        assert_eq!(searched(&conn, "髪"), ["red_hair"]);
        assert_eq!(searched(&conn, "猫"), ["cat", "cat_ears"]);
        assert_eq!(searched(&conn, "耳"), ["cat_ears"]);
        let found = search(&conn, "ネコ", 5).unwrap();
        assert_eq!(names(&found), ["cat", "cat_ears"], "another Japanese name");
    }

    #[test]
    fn english_finds_a_name_an_alias_or_a_word_however_it_is_separated() {
        let (_dir, conn) = desk(false);
        assert_eq!(searched(&conn, "red h"), ["red_hair"]);
        assert_eq!(searched(&conn, "Red_Hair"), ["red_hair"]);
        assert_eq!(searched(&conn, "redh"), ["red_hair"]);
        assert_eq!(searched(&conn, "hair"), ["long_hair", "red_hair"]);
        assert_eq!(searched(&conn, "tshirt"), ["t-shirt"]);
        let found = search(&conn, "redhead", 5).unwrap();
        assert_eq!(
            (names(&found), found[0].matched),
            (vec!["red_hair"], "alias")
        );
    }

    #[test]
    fn a_search_holds_no_more_than_asked_and_nothing_for_nothing_typed() {
        let (_dir, conn) = desk(false);
        assert_eq!(search(&conn, "a", 2).unwrap().len(), 2);
        assert!(search(&conn, "  ", 20).unwrap().is_empty());
        assert!(search(&conn, "zzzz", 20).unwrap().is_empty());
    }

    #[test]
    fn a_hidden_tag_is_found_only_while_the_restricted_categories_are_on() {
        let (_dir, conn) = desk(false);
        for typed in ["mihon", "みほん", "見本", "sample_r", "sample"] {
            assert!(
                !searched(&conn, typed).contains(&"sample_restricted".to_owned()),
                "{typed}"
            );
        }
        let (_dir, conn) = desk(true);
        for typed in ["mihon", "みほん", "見本", "sample_r"] {
            assert_eq!(searched(&conn, typed), ["sample_restricted"], "{typed}");
        }
    }

    #[test]
    fn the_tree_counts_the_tags_of_each_slot_shown_in_the_order_of_the_pins() {
        let (_dir, conn) = desk(false);
        let order = ["clothing".to_owned(), "appearance".to_owned()];
        let tree = categories(&conn, &order).unwrap();
        let ids: Vec<&str> = tree.iter().map(|category| category.id.as_str()).collect();
        assert_eq!(
            ids,
            ["clothing", "appearance", "creature", "other", "scenery"]
        );
        let appearance = &tree[1];
        assert_eq!(appearance.count, 4);
        assert_eq!(
            appearance.slots,
            [
                Slot {
                    id: "appearance:anatomy".into(),
                    count: 1
                },
                Slot {
                    id: "appearance:eyes".into(),
                    count: 1
                },
                Slot {
                    id: "appearance:hair".into(),
                    count: 2
                },
            ]
        );
        assert!(!ids.contains(&"pose"), "only the hidden tag is posed");
        let (_dir, conn) = desk(true);
        let tree = categories(&conn, &order).unwrap();
        assert!(
            tree.iter()
                .any(|category| category.id == "pose" && category.count == 1)
        );
    }

    #[test]
    fn a_list_holds_the_tags_of_a_slot_or_a_category_the_most_used_first_a_page_at_a_time() {
        let (_dir, conn) = desk(false);
        let (tags, total) = list(&conn, &Of::Slot("appearance:hair".into()), "", 0, 10).unwrap();
        let names: Vec<&str> = tags.iter().map(|tag| tag.name.as_str()).collect();
        assert_eq!((names, total), (vec!["long_hair", "red_hair"], 2));
        assert_eq!(tags[0].category, "appearance");
        let (tags, total) = list(&conn, &Of::Category("appearance".into()), "", 1, 2).unwrap();
        let names: Vec<&str> = tags.iter().map(|tag| tag.name.as_str()).collect();
        assert_eq!((names, total), (vec!["red_hair", "red_eyes"], 4));
        let (tags, total) = list(&conn, &Of::Slot("pose:posture".into()), "", 0, 10).unwrap();
        assert_eq!((tags.len(), total), (0, 0), "the hidden tag is not listed");
        let (_dir, conn) = desk(true);
        let (_, total) = list(&conn, &Of::Category("pose".into()), "", 0, 10).unwrap();
        assert_eq!(total, 1);
    }

    #[test]
    fn a_list_is_narrowed_by_what_is_typed_in_romaji_kana_english_or_japanese() {
        let (_dir, conn) = desk(false);
        let names = |typed: &str| -> Vec<String> {
            list(&conn, &Of::Category("appearance".into()), typed, 0, 10)
                .unwrap()
                .0
                .into_iter()
                .map(|tag| tag.name)
                .collect()
        };
        assert_eq!(
            names("akame"),
            ["red_eyes"],
            "romaji as the kana it reads as"
        );
        assert_eq!(names("あかめ"), ["red_eyes"]);
        assert_eq!(
            names("Long H"),
            ["long_hair"],
            "folded as a search folds it"
        );
        assert_eq!(names("赤髪"), ["red_hair"]);
        assert_eq!(names("  "), names(""), "nothing typed narrows nothing");
        let (_, total) = list(&conn, &Of::Slot("appearance:hair".into()), "eyes", 0, 10).unwrap();
        assert_eq!(total, 0, "within the slot");
    }

    #[test]
    fn an_entry_tells_all_of_a_tag_shown_and_nothing_of_a_hidden_one() {
        let (_dir, conn) = desk(false);
        let red = entry(&conn, "red_hair").unwrap().unwrap();
        assert_eq!(red.aliases, ["redhead"]);
        assert_eq!(red.tag.kind_of_tag, Kind::General);
        assert_eq!(
            red.dictionary,
            Some(Values {
                ja: Some("赤髪".into()),
                reading: Some("あかかみ".into()),
                slot: Some("appearance:hair".into())
            })
        );
        assert_eq!(red.own, None);
        assert_eq!(entry(&conn, "cat").unwrap().unwrap().ja_more, ["ネコ"]);
        assert_eq!(entry(&conn, "sample_restricted").unwrap(), None);
        assert_eq!(entry(&conn, "missing").unwrap(), None);
        let (_dir, conn) = desk(true);
        assert!(entry(&conn, "sample_restricted").unwrap().is_some());
    }

    fn values(ja: Option<&str>, reading: Option<&str>, slot: Option<&str>) -> Values {
        Values {
            ja: ja.map(str::to_owned),
            reading: reading.map(str::to_owned),
            slot: slot.map(str::to_owned),
        }
    }

    #[test]
    fn an_override_wins_in_the_search_and_the_old_words_find_it_no_more() {
        let (_dir, conn) = desk(false);
        let own = values(Some("紅眼"), Some("コウガン"), None);
        let detail = set_override(&conn, "red_eyes", &own, 5).unwrap();
        assert_eq!(detail.tag.ja.as_deref(), Some("紅眼"));
        assert_eq!(
            detail.tag.reading.as_deref(),
            Some("こうがん"),
            "kept in hiragana"
        );
        assert!(detail.tag.overridden);
        assert_eq!(
            detail.own,
            Some(values(Some("紅眼"), Some("こうがん"), None))
        );
        assert_eq!(searched(&conn, "kougan"), ["red_eyes"]);
        assert_eq!(searched(&conn, "紅"), ["red_eyes"]);
        assert_eq!(searched(&conn, "akame"), Vec::<String>::new());
        assert_eq!(searched(&conn, "赤目"), Vec::<String>::new());
        assert_eq!(
            searched(&conn, "red_e"),
            ["red_eyes"],
            "its name finds it still"
        );
        let found = search(&conn, "kou", 5).unwrap();
        assert_eq!(found[0].tag.ja.as_deref(), Some("紅眼"));
    }

    #[test]
    fn a_japanese_name_in_kana_given_alone_is_its_own_reading() {
        let (_dir, conn) = desk(false);
        let detail = set_override(
            &conn,
            "lighthouse",
            &values(Some("ライトハウス"), None, None),
            5,
        )
        .unwrap();
        assert_eq!(detail.tag.reading.as_deref(), Some("らいとはうす"));
        assert_eq!(searched(&conn, "raito"), ["lighthouse"]);
        assert_eq!(
            searched(&conn, "toudai"),
            Vec::<String>::new(),
            "the old reading was of the old name"
        );
        let detail =
            set_override(&conn, "lighthouse", &values(Some("灯明台"), None, None), 6).unwrap();
        assert_eq!(detail.tag.reading, None, "no reading is made of kanji");
    }

    #[test]
    fn an_overridden_slot_moves_the_tag_in_the_tree_and_the_lists() {
        let (_dir, conn) = desk(false);
        set_override(
            &conn,
            "lighthouse",
            &values(None, None, Some("scenery:props")),
            5,
        )
        .unwrap();
        let (tags, _) = list(&conn, &Of::Slot("scenery:props".into()), "", 0, 10).unwrap();
        assert_eq!(
            tags.iter().map(|tag| tag.name.as_str()).collect::<Vec<_>>(),
            ["lighthouse"]
        );
        let (_, total) = list(&conn, &Of::Slot("scenery:setting".into()), "", 0, 10).unwrap();
        assert_eq!(total, 0);
        let tree = categories(&conn, &[]).unwrap();
        let scenery = tree
            .iter()
            .find(|category| category.id == "scenery")
            .unwrap();
        assert!(scenery.slots.contains(&Slot {
            id: "scenery:props".into(),
            count: 1
        }));
    }

    #[test]
    fn a_tag_the_dictionary_lacks_is_the_users_own() {
        let (_dir, conn) = desk(false);
        let detail = set_override(
            &conn,
            "my_lantern",
            &values(Some("手提げ灯"), Some("てさげとう"), None),
            5,
        )
        .unwrap();
        assert_eq!(detail.tag.kind_of_tag, Kind::Custom);
        assert_eq!(detail.tag.slot, "other:unclassified");
        assert_eq!(detail.dictionary, None);
        assert_eq!(searched(&conn, "tesage"), ["my_lantern"]);
        assert_eq!(searched(&conn, "my_l"), ["my_lantern"]);
        assert_eq!(overrides(&conn).unwrap()[0].tag.name, "my_lantern");
    }

    #[test]
    fn an_override_is_changed_and_let_go_of() {
        let (_dir, conn) = desk(false);
        set_override(&conn, "cat", &values(Some("ネコ科"), None, None), 5).unwrap();
        set_override(
            &conn,
            "shirt",
            &values(None, None, Some("clothing:outfit")),
            6,
        )
        .unwrap();
        let listed: Vec<String> = overrides(&conn)
            .unwrap()
            .into_iter()
            .map(|detail| detail.tag.name)
            .collect();
        assert_eq!(listed, ["shirt", "cat"], "the last changed first");
        let changed =
            set_override(&conn, "cat", &values(None, None, Some("creature:pet")), 7).unwrap();
        assert_eq!(
            changed.tag.ja.as_deref(),
            Some("猫"),
            "what is not given again is the dictionary's"
        );
        delete_override(&conn, "cat").unwrap();
        let cat = entry(&conn, "cat").unwrap().unwrap();
        assert_eq!(
            (cat.tag.slot.as_str(), cat.tag.overridden, cat.own),
            ("creature:animal", false, None)
        );
        assert_eq!(searched(&conn, "neko")[0], "cat");
        assert!(matches!(
            delete_override(&conn, "cat"),
            Err(Refused::NotFound(_))
        ));
    }

    #[test]
    fn an_override_of_nothing_or_of_the_wrong_form_is_refused() {
        let (_dir, conn) = desk(false);
        for (name, given) in [
            ("cat", values(None, None, None)),
            ("cat", values(Some("  "), None, None)),
            ("cat", values(None, Some("neko"), None)),
            ("cat", values(None, Some("猫"), None)),
            ("cat", values(None, None, Some("animal"))),
            ("cat", values(None, None, Some("Creature:Animal"))),
            ("  ", values(Some("猫"), None, None)),
        ] {
            assert!(
                matches!(set_override(&conn, name, &given, 1), Err(Refused::Bad(_))),
                "{name:?} {given:?}"
            );
        }
        assert!(overrides(&conn).unwrap().is_empty());
    }

    #[test]
    fn a_hidden_tag_takes_no_override_while_it_is_hidden() {
        let (_dir, conn) = desk(false);
        let given = values(Some("見本の語"), None, None);
        assert!(matches!(
            set_override(&conn, "sample_restricted", &given, 1),
            Err(Refused::NotFound(_))
        ));
        assert!(overrides(&conn).unwrap().is_empty());
        let (_dir, conn) = desk(true);
        set_override(&conn, "sample_restricted", &given, 1).unwrap();
        assert_eq!(overrides(&conn).unwrap().len(), 1);
    }

    #[test]
    fn the_overrides_outlast_the_dictionary_and_win_over_the_next_one() {
        let (dir, conn) = desk(false);
        set_override(
            &conn,
            "red_eyes",
            &values(Some("紅眼"), Some("こうがん"), None),
            5,
        )
        .unwrap();
        detach(&conn).unwrap();
        // without a dictionary, the user's own words alone
        assert_eq!(
            attach(&conn, &dir.path().join("missing.sqlite3"), false).unwrap(),
            None
        );
        assert_eq!(searched(&conn, "kougan"), ["red_eyes"]);
        assert_eq!(searched(&conn, "akage"), Vec::<String>::new());
        let path = dir.path().join("next.sqlite3");
        dictionary::write(
            &path,
            &entries(),
            "v2",
            2,
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
        assert_eq!(
            attach(&conn, &path, false)
                .unwrap()
                .map(|installed| installed.version),
            Some("v2".into())
        );
        let found = search(&conn, "kougan", 5).unwrap();
        assert_eq!((names(&found), found[0].tag.posts), (vec!["red_eyes"], 600));
        assert_eq!(searched(&conn, "akame"), Vec::<String>::new());
    }

    #[test]
    fn an_item_names_a_tag_by_its_name_however_it_is_written_and_an_alias_is_only_told() {
        let (_dir, conn) = desk(false);
        // the name with its words run together is the name all the same
        for written in ["red hair", "red_hair", "Red Hair", "redhair"] {
            assert_eq!(
                resolve(&conn, written).unwrap(),
                Some(Known::Tag("red_hair".to_owned(), Kind::General)),
                "{written}"
            );
        }
        for written in ["redhead", "RedHead"] {
            assert_eq!(
                resolve(&conn, written).unwrap(),
                Some(Known::Alias("red_hair".to_owned())),
                "{written}"
            );
        }
        assert_eq!(
            resolve(&conn, "akashi sample").unwrap(),
            Some(Known::Tag("akashi_sample".to_owned(), Kind::Character))
        );
        for written in ["赤髪", "hair", "red", "a lighthouse on a cliff", ""] {
            assert_eq!(resolve(&conn, written).unwrap(), None, "{written}");
        }
    }

    #[test]
    fn an_item_names_the_users_own_tag_and_no_hidden_one_while_it_is_hidden() {
        let (_dir, conn) = desk(false);
        set_override(
            &conn,
            "my_lantern",
            &values(Some("手提げ灯"), None, None),
            5,
        )
        .unwrap();
        assert_eq!(
            resolve(&conn, "my lantern").unwrap(),
            Some(Known::Tag("my_lantern".to_owned(), Kind::Custom))
        );
        assert_eq!(resolve(&conn, "sample restricted").unwrap(), None);
        let (_dir, conn) = desk(true);
        assert_eq!(
            resolve(&conn, "sample restricted").unwrap(),
            Some(Known::Tag("sample_restricted".to_owned(), Kind::General))
        );
    }

    #[test]
    fn a_candidate_tells_what_to_write_for_it() {
        let (_dir, conn) = desk(false);
        let found = search(&conn, "redhead", 1).unwrap();
        assert_eq!(found[0].insert, "red hair");
        let json = serde_json::to_value(&found[0]).unwrap();
        assert_eq!(json["insert"], "red hair");
        assert_eq!(search(&conn, "t-sh", 1).unwrap()[0].insert, "t-shirt");
    }

    #[test]
    fn a_dictionary_of_another_form_is_not_attached() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(dictionary::FILE);
        dictionary::write(
            &path,
            &entries(),
            "v1",
            1,
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
        Connection::open(&path)
            .unwrap()
            .execute("UPDATE meta SET value = '999' WHERE key = 'format'", [])
            .unwrap();
        let conn = crate::db::memory();
        assert_eq!(attach(&conn, &path, true).unwrap(), None);
        assert!(search(&conn, "aka", 5).unwrap().is_empty());
        std::fs::write(&path, "no database").unwrap();
        assert_eq!(attach(&conn, &path, true).unwrap(), None);
    }
}
