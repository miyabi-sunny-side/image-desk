//! The restricted categories, in one place: which tags are kept out of sight while
//! `IMAGE_DESK_RESTRICTED_CATEGORIES` is off, and the views of the dictionary that every search,
//! list and tree of the desk reads it through.
//!
//! A tag is restricted when a restricted group of Danbooru's tag groups (named in `tags.yaml`)
//! holds it. Danbooru's other groups place a tag outside them. A tag no group holds cannot be
//! told apart, so it is shown only when its type says what it is: the name of a work, a
//! character or an artist, or a tag about the picture file.
use serde::{Deserialize, Serialize};

/// Danbooru's type of a tag, or the user's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    General,
    Character,
    Copyright,
    Artist,
    Meta,
    /// A tag the user added, which the dictionary does not have.
    Custom,
}

/// What the sources tell of a tag that decides whether it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facts {
    /// A restricted group holds it.
    pub restricted: bool,
    /// Another group holds it.
    pub grouped: bool,
    pub kind: Kind,
}

/// Whether the tag of `facts` is kept out of sight while the restricted categories are off.
#[must_use]
pub fn hidden(facts: Facts) -> bool {
    facts.restricted || (!facts.grouped && facts.kind == Kind::General)
}

/// The views of the attached dictionary (`dict`) that all reads go through: `dict_tags` and
/// `dict_terms`, without the hidden tags unless the restricted categories are `on`.
#[must_use]
pub fn views(on: bool) -> String {
    let shown = if on { "" } else { " WHERE hidden = 0" };
    format!(
        "DROP VIEW IF EXISTS temp.dict_tags;
         DROP VIEW IF EXISTS temp.dict_terms;
         CREATE TEMP VIEW dict_tags AS SELECT * FROM dict.tags{shown};
         CREATE TEMP VIEW dict_terms AS SELECT * FROM dict.terms{shown};"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    fn facts(restricted: bool, grouped: bool, kind: Kind) -> Facts {
        Facts {
            restricted,
            grouped,
            kind,
        }
    }

    #[test]
    fn a_tag_of_a_restricted_group_is_hidden_whatever_else_holds_it() {
        for kind in [
            Kind::General,
            Kind::Character,
            Kind::Copyright,
            Kind::Artist,
            Kind::Meta,
        ] {
            for grouped in [false, true] {
                assert!(
                    hidden(facts(true, grouped, kind)),
                    "{kind:?}, grouped: {grouped}"
                );
            }
        }
    }

    #[test]
    fn a_general_tag_is_shown_once_another_group_places_it() {
        assert!(!hidden(facts(false, true, Kind::General)));
        assert!(
            hidden(facts(false, false, Kind::General)),
            "no group holds it"
        );
    }

    #[test]
    fn a_name_or_a_tag_of_the_file_is_shown_by_its_type() {
        for kind in [
            Kind::Character,
            Kind::Copyright,
            Kind::Artist,
            Kind::Meta,
            Kind::Custom,
        ] {
            assert!(!hidden(facts(false, false, kind)), "{kind:?}");
        }
    }

    /// A dictionary of two tags, `shown` and `kept`, the second hidden, each with one term.
    fn dictionary() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "ATTACH ':memory:' AS dict;
             CREATE TABLE dict.tags (id INTEGER PRIMARY KEY, name TEXT, hidden INTEGER);
             CREATE TABLE dict.terms (term TEXT, tag INTEGER, hidden INTEGER);
             INSERT INTO dict.tags VALUES (1, 'shown', 0), (2, 'kept', 1);
             INSERT INTO dict.terms VALUES ('shown', 1, 0), ('kept', 2, 1);",
        )
        .unwrap();
        conn
    }

    fn names(conn: &Connection, sql: &str) -> Vec<String> {
        let mut found = conn.prepare(sql).unwrap();
        found
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    #[test]
    fn the_views_leave_out_the_hidden_tags_while_the_switch_is_off() {
        let conn = dictionary();
        conn.execute_batch(&views(false)).unwrap();
        assert_eq!(names(&conn, "SELECT name FROM dict_tags"), ["shown"]);
        assert_eq!(names(&conn, "SELECT term FROM dict_terms"), ["shown"]);
    }

    #[test]
    fn the_views_hold_every_tag_while_the_switch_is_on() {
        let conn = dictionary();
        conn.execute_batch(&views(true)).unwrap();
        assert_eq!(
            names(&conn, "SELECT name FROM dict_tags ORDER BY id"),
            ["shown", "kept"]
        );
        assert_eq!(
            names(&conn, "SELECT term FROM dict_terms ORDER BY tag"),
            ["shown", "kept"]
        );
    }

    #[test]
    fn the_views_are_made_anew_when_the_dictionary_is_attached_again() {
        let conn = dictionary();
        conn.execute_batch(&views(true)).unwrap();
        conn.execute_batch(&views(false)).unwrap();
        assert_eq!(names(&conn, "SELECT name FROM dict_tags"), ["shown"]);
    }
}
