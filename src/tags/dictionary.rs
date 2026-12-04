//! The dictionary file (`tags.sqlite3` in the state directory): an SQLite database made whole
//! by each fetch, and read only. Beside the tags, it keeps the terms they are looked up by:
//! each folded form of a name, an alias, a Japanese name and a reading, in order, so that a
//! prefix is a range of them.
use rusqlite::{Connection, params};
use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

use super::sources::Entry;
use super::text::{compact, fold};

/// The file of the dictionary in the state directory.
pub const FILE: &str = image_desk_paths::in_state::TAG_DICTIONARY;

/// The tables of a dictionary. `hidden` marks what is kept out of sight while the restricted
/// categories are off, and is copied to the terms so that a search leaves them out as it goes.
pub const SCHEMA: &str = "
    CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
    CREATE TABLE tags (
        id INTEGER PRIMARY KEY,
        name TEXT NOT NULL UNIQUE,
        type TEXT NOT NULL,
        slot TEXT NOT NULL,
        posts INTEGER NOT NULL,
        -- JSON arrays
        aliases TEXT NOT NULL,
        ja_more TEXT NOT NULL,
        ja TEXT,
        reading TEXT,
        hidden INTEGER NOT NULL
    );
    CREATE INDEX tags_by_slot ON tags (slot, posts DESC);
    CREATE TABLE terms (
        term TEXT NOT NULL,
        tag INTEGER NOT NULL,
        field INTEGER NOT NULL,
        place INTEGER NOT NULL,
        posts INTEGER NOT NULL,
        hidden INTEGER NOT NULL,
        PRIMARY KEY (term, tag, field, place)
    ) WITHOUT ROWID;
";

/// What a term was made from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Field {
    Name = 0,
    Alias = 1,
    Ja = 2,
    Reading = 3,
    /// Another Japanese name.
    JaMore = 4,
}

/// Where in what it was made from a term begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Place {
    /// At its beginning: the whole of it is the term.
    Start = 0,
    /// At a word of an English name.
    Word = 1,
    /// Inside a Japanese name.
    Inside = 2,
}

/// A form a tag is looked up by.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Term {
    pub text: String,
    pub field: Field,
    pub place: Place,
}

/// How long a Japanese name is looked up from inside: past it, from its beginning alone.
const INSIDE: usize = 16;

/// The terms of a tag of `name`, with its `aliases`, Japanese name `ja`, other Japanese names
/// and the `readings` of `ja`: each folded, an English one also without the separators of its
/// words and from each word on, a Japanese name also from each of its characters on.
#[must_use]
pub fn terms(
    name: &str,
    aliases: &[String],
    ja: Option<&str>,
    ja_more: &[String],
    readings: &[String],
) -> Vec<Term> {
    let mut terms: Vec<Term> = Vec::new();
    let mut add = |text: &str, field: Field, place: Place| {
        if text.is_empty() {
            return;
        }
        let term = Term {
            text: text.to_owned(),
            field,
            place,
        };
        if !terms.contains(&term) {
            terms.push(term);
        }
    };
    let english = |add: &mut dyn FnMut(&str, Field, Place), text: &str, field: Field| {
        let folded = fold(text);
        add(&folded, field, Place::Start);
        add(&compact(&folded), field, Place::Start);
        folded
    };
    let folded = english(&mut add, name, Field::Name);
    for (at, _) in folded.match_indices('_') {
        add(&folded[at + 1..], Field::Name, Place::Word);
    }
    for alias in aliases {
        english(&mut add, alias, Field::Alias);
    }
    if let Some(ja) = ja {
        let folded = fold(ja);
        add(&folded, Field::Ja, Place::Start);
        for (at, _) in folded.char_indices().skip(1).take(INSIDE - 1) {
            add(&folded[at..], Field::Ja, Place::Inside);
        }
    }
    for more in ja_more {
        add(&fold(more), Field::JaMore, Place::Start);
    }
    for reading in readings {
        add(&fold(reading), Field::Reading, Place::Start);
    }
    terms
}

/// What a dictionary written holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Written {
    pub tags: usize,
    pub hidden: usize,
    pub terms: usize,
}

/// When a dictionary made `now` is told to have been made: then, but after the one in use (made
/// `in_use`), so that a dictionary made anew is told apart from it, which the page reads the
/// lists again by, even in the same millisecond or with the clock put back.
#[must_use]
pub fn made_at(now: i64, in_use: Option<i64>) -> i64 {
    in_use.map_or(now, |was| now.max(was + 1))
}

/// Writes a dictionary of `entries`, made from the pins of `version` and told to have been made
/// at `built`, at `path`, telling each step to `told` (rows done, rows in all). It stops when
/// `stop` is set.
///
/// # Errors
///
/// When the file cannot be written, or it was stopped: what is at `path` is then no
/// dictionary.
pub fn write(
    path: &Path,
    entries: &[Entry],
    version: &str,
    built: i64,
    stop: &AtomicBool,
    mut told: impl FnMut(u64, u64),
) -> Result<Written, String> {
    let failed = |error: rusqlite::Error| format!("{}: {error}", path.display());
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            return Err(format!("{}: {error}", path.display()));
        }
        _ => {}
    }
    let mut conn = Connection::open(path).map_err(failed)?;
    // a file that is not whole is made anew, so nothing is kept to roll back with
    conn.execute_batch("PRAGMA journal_mode = OFF; PRAGMA synchronous = OFF;")
        .map_err(failed)?;
    conn.execute_batch(SCHEMA).map_err(failed)?;
    let rows = rows(entries);
    let all = u64::try_from(entries.len() + rows.len()).unwrap_or(u64::MAX);
    let mut done: u64 = 0;
    let mut advance = || -> Result<(), String> {
        done += 1;
        if done.is_multiple_of(STEP) || done == all {
            if stop.load(Ordering::Relaxed) {
                return Err(STOPPED.to_owned());
            }
            told(done, all);
        }
        Ok(())
    };
    if stop.load(Ordering::Relaxed) {
        return Err(STOPPED.to_owned());
    }
    let tx = conn.transaction().map_err(failed)?;
    {
        let mut add = tx
            .prepare(
                "INSERT INTO tags (id, name, type, slot, posts, aliases, ja_more, ja, reading, \
                 hidden) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )
            .map_err(failed)?;
        for (at, entry) in entries.iter().enumerate() {
            add.execute(params![
                id(at),
                entry.name,
                word(entry.kind),
                entry.slot,
                entry.posts,
                serde_json::to_string(&entry.aliases).unwrap_or_default(),
                serde_json::to_string(&entry.ja_more).unwrap_or_default(),
                entry.ja,
                entry.readings.first(),
                entry.hidden,
            ])
            .map_err(failed)?;
            advance()?;
        }
        let mut add = tx
            .prepare(
                "INSERT INTO terms (term, tag, field, place, posts, hidden) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )
            .map_err(failed)?;
        for (term, tag, posts, hidden) in &rows {
            let (field, place) = (term.field as u8, term.place as u8);
            add.execute(params![term.text, tag, field, place, posts, hidden])
                .map_err(failed)?;
            advance()?;
        }
    }
    let written = Written {
        tags: entries.len(),
        hidden: entries.iter().filter(|entry| entry.hidden).count(),
        terms: rows.len(),
    };
    {
        let mut meta = tx
            .prepare("INSERT INTO meta (key, value) VALUES (?1, ?2)")
            .map_err(failed)?;
        for (key, value) in [
            ("version", version.to_owned()),
            ("format", super::pins::FORMAT.to_string()),
            ("built", built.to_string()),
            ("tags", written.tags.to_string()),
            ("hidden", written.hidden.to_string()),
        ] {
            meta.execute(params![key, value]).map_err(failed)?;
        }
    }
    tx.commit().map_err(failed)?;
    conn.execute_batch("ANALYZE;").map_err(failed)?;
    Ok(written)
}

/// What is said when a write was stopped: as a fetch says it.
const STOPPED: &str = crate::fetch::STOPPED;

/// The id of the tag at `at` of the entries.
fn id(at: usize) -> i64 {
    i64::try_from(at + 1).unwrap_or(i64::MAX)
}

/// The word the dictionary keeps `kind` by.
fn word(kind: super::restricted::Kind) -> String {
    serde_json::to_value(kind)
        .ok()
        .and_then(|kind| kind.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// The terms of `entries`, each with the id of its tag, its posts and whether it is hidden, in
/// the order of the table.
fn rows(entries: &[Entry]) -> Vec<(Term, i64, i64, bool)> {
    let mut rows = Vec::new();
    for (at, entry) in entries.iter().enumerate() {
        let made = terms(
            &entry.name,
            &entry.aliases,
            entry.ja.as_deref(),
            &entry.ja_more,
            &entry.readings,
        );
        rows.extend(
            made.into_iter()
                .map(|term| (term, id(at), entry.posts, entry.hidden)),
        );
    }
    rows.sort_unstable_by(|one, other| {
        one.0
            .text
            .cmp(&other.0.text)
            .then(one.1.cmp(&other.1))
            .then(one.0.field.cmp(&other.0.field))
            .then(one.0.place.cmp(&other.0.place))
    });
    rows
}

/// How many rows are written between two words of progress.
const STEP: u64 = 10_000;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tags::restricted::Kind;

    #[test]
    fn a_dictionary_made_anew_is_told_apart_from_the_one_in_use_by_when_it_was_made() {
        assert_eq!(made_at(5_000, None), 5_000);
        assert_eq!(made_at(5_000, Some(3_000)), 5_000);
        assert_eq!(
            made_at(5_000, Some(5_000)),
            5_001,
            "in the same millisecond"
        );
        assert_eq!(
            made_at(5_000, Some(9_000)),
            9_001,
            "with the clock put back"
        );
    }

    fn texts(terms: &[Term], field: Field, place: Place) -> Vec<&str> {
        let mut texts: Vec<&str> = terms
            .iter()
            .filter(|term| term.field == field && term.place == place)
            .map(|term| term.text.as_str())
            .collect();
        texts.sort_unstable();
        texts
    }

    #[test]
    fn a_name_is_looked_up_whole_without_its_separators_and_from_each_word() {
        let terms = terms("Looking_at_Viewer", &[], None, &[], &[]);
        assert_eq!(
            texts(&terms, Field::Name, Place::Start),
            ["looking_at_viewer", "lookingatviewer"]
        );
        assert_eq!(
            texts(&terms, Field::Name, Place::Word),
            ["at_viewer", "viewer"]
        );
    }

    #[test]
    fn an_alias_is_looked_up_whole_and_without_its_separators() {
        let terms = terms(
            "red_hair",
            &["red-head".into(), "redhead".into()],
            None,
            &[],
            &[],
        );
        assert_eq!(
            texts(&terms, Field::Alias, Place::Start),
            ["red-head", "redhead"]
        );
        assert!(texts(&terms, Field::Alias, Place::Word).is_empty());
    }

    #[test]
    fn a_japanese_name_is_looked_up_from_each_of_its_characters() {
        let terms = terms(
            "x",
            &[],
            Some("ロングヘア"),
            &["長い髪".into()],
            &["ろんぐへあ".into()],
        );
        assert_eq!(texts(&terms, Field::Ja, Place::Start), ["ろんぐへあ"]);
        assert_eq!(
            texts(&terms, Field::Ja, Place::Inside),
            ["あ", "ぐへあ", "へあ", "んぐへあ"]
        );
        assert_eq!(texts(&terms, Field::JaMore, Place::Start), ["長い髪"]);
        assert_eq!(texts(&terms, Field::Reading, Place::Start), ["ろんぐへあ"]);
    }

    #[test]
    fn a_long_japanese_name_is_looked_up_from_inside_no_further_than_its_first_characters() {
        let long: String = "あ".repeat(10) + &"い".repeat(30);
        let terms = terms("x", &[], Some(&long), &[], &[]);
        let inside = texts(&terms, Field::Ja, Place::Inside);
        assert_eq!(inside.len(), INSIDE - 1, "{inside:?}");
    }

    #[test]
    fn a_term_is_made_once() {
        let terms = terms("smile", &["smile".into(), "Smile".into()], None, &[], &[]);
        assert_eq!(terms.len(), 2, "{terms:?}");
        let mut unique = terms.clone();
        unique.dedup();
        assert_eq!(unique, terms);
    }

    fn entry(name: &str, posts: i64, hidden: bool) -> Entry {
        Entry {
            name: name.into(),
            kind: Kind::General,
            slot: "scenery:setting".into(),
            posts,
            aliases: vec![format!("{name}_alias")],
            ja: Some("灯台".into()),
            ja_more: vec!["とうだい".into()],
            readings: vec!["とうだい".into()],
            hidden,
        }
    }

    #[test]
    fn a_dictionary_holds_its_tags_their_terms_and_what_made_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let entries = [
            entry("lighthouse", 50, false),
            entry("sample_restricted", 5, true),
        ];
        let mut steps = Vec::new();
        let written = write(
            &path,
            &entries,
            "v1",
            1_000,
            &AtomicBool::new(false),
            |done, all| {
                steps.push((done, all));
            },
        )
        .unwrap();
        assert_eq!((written.tags, written.hidden), (2, 1));
        assert!(written.terms > 4);
        assert_eq!(steps.last().map(|(done, all)| done == all), Some(true));
        let conn = Connection::open(&path).unwrap();
        let version: String = conn
            .query_row("SELECT value FROM meta WHERE key = 'version'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(version, "v1");
        let format: String = conn
            .query_row("SELECT value FROM meta WHERE key = 'format'", [], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(format, crate::tags::pins::FORMAT.to_string());
        let (name, aliases, hidden): (String, String, bool) = conn
            .query_row(
                "SELECT name, aliases, hidden FROM tags WHERE id = 2",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap();
        assert_eq!(
            (name.as_str(), aliases.as_str(), hidden),
            ("sample_restricted", "[\"sample_restricted_alias\"]", true)
        );
        let hidden_terms: i64 = conn
            .query_row(
                "SELECT count(*) FROM terms WHERE tag = 2 AND hidden = 1",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(hidden_terms > 0, "the terms of a hidden tag are hidden");
    }

    #[test]
    fn a_dictionary_is_written_anew_over_what_was_there() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        std::fs::write(&path, "left from before").unwrap();
        let written = write(
            &path,
            &[entry("lighthouse", 1, false)],
            "v2",
            2_000,
            &AtomicBool::new(false),
            |_, _| {},
        )
        .unwrap();
        assert_eq!(written.tags, 1);
    }

    #[test]
    fn a_stopped_write_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let error = write(
            &path,
            &[entry("lighthouse", 1, false)],
            "v3",
            3_000,
            &AtomicBool::new(true),
            |_, _| {},
        )
        .unwrap_err();
        assert!(error.contains("stopped"), "{error}");
    }
}
