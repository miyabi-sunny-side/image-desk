//! The restricted categories, in one place: which tags are kept out of sight while
//! `IMAGE_DESK_RESTRICTED_CATEGORIES` is off, and the views of the dictionary that every search,
//! list and tree of the desk reads it through.
//!
//! A tag is restricted when a restricted group of Danbooru's tag groups (named in `tags.yaml`)
//! holds it, and is then hidden. Danbooru's other groups place a tag outside them. A tag no
//! group holds is shown when its type says what it is (the name of a work, a character or an
//! artist, a tag about the picture file, or the user's own), and a general one when the slot of
//! the taxonomy it is in holds few restricted tags: among the general tags of its slot that a
//! group holds, fewer than the share `tags.yaml` sets (`restricted_share`) are restricted.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use super::sources::UNCLASSIFIED;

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
    /// Its slot shows the general tags no group holds: see [`clear`].
    pub clear: bool,
}

/// Whether the tag of `facts` is kept out of sight while the restricted categories are off.
#[must_use]
pub fn hidden(facts: Facts) -> bool {
    facts.restricted || (!facts.grouped && facts.kind == Kind::General && !facts.clear)
}

/// How few general tags a group holds of a slot tell too little of it: below this, one tag
/// moves the share of the slot by more than five points.
pub const FEWEST: u32 = 20;

/// The general tags of a slot that the groups hold, and how many of them are restricted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Share {
    pub grouped: u32,
    pub restricted: u32,
}

/// How many general tags each slot has that the groups hold, and how many of them are
/// restricted, of `tags` (each its slot, and its facts but [`Facts::clear`]).
#[must_use]
pub fn shares<'a>(tags: impl IntoIterator<Item = (&'a str, Facts)>) -> HashMap<String, Share> {
    let mut shares: HashMap<String, Share> = HashMap::new();
    for (slot, facts) in tags {
        if facts.kind != Kind::General || !(facts.restricted || facts.grouped) {
            continue;
        }
        let share = shares.entry(slot.to_owned()).or_default();
        share.grouped += 1;
        share.restricted += u32::from(facts.restricted);
    }
    shares
}

/// Whether the general tags of `slot` that no group holds are shown: the slot has a share of
/// `shares`, enough of its tags are held by a group ([`FEWEST`]), and fewer than `limit` of
/// those are restricted. The taxonomy's slot for a tag it could not place is no slot.
#[must_use]
pub fn clear<S: std::hash::BuildHasher>(
    slot: &str,
    shares: &HashMap<String, Share, S>,
    limit: f64,
) -> bool {
    if slot == UNCLASSIFIED {
        return false;
    }
    shares.get(slot).is_some_and(|share| {
        share.grouped >= FEWEST && f64::from(share.restricted) < limit * f64::from(share.grouped)
    })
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
            clear: false,
        }
    }

    fn clear_slot(facts: Facts) -> Facts {
        Facts {
            clear: true,
            ..facts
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
                assert!(
                    hidden(clear_slot(facts(true, grouped, kind))),
                    "{kind:?}, grouped: {grouped}, of a clear slot"
                );
            }
        }
    }

    #[test]
    fn a_general_tag_is_shown_once_another_group_places_it() {
        assert!(!hidden(facts(false, true, Kind::General)));
    }

    #[test]
    fn a_general_tag_no_group_holds_is_shown_as_its_slot_says() {
        assert!(!hidden(clear_slot(facts(false, false, Kind::General))));
        assert!(
            hidden(facts(false, false, Kind::General)),
            "its slot holds many restricted tags"
        );
    }

    /// `restricted` restricted general tags of `slot` and `others` other general tags a group
    /// holds.
    fn slot(slot: &str, restricted: u32, others: u32) -> Vec<(String, Facts)> {
        let general = |restricted| {
            (
                slot.to_owned(),
                facts(restricted, !restricted, Kind::General),
            )
        };
        (0..restricted)
            .map(|_| general(true))
            .chain((0..others).map(|_| general(false)))
            .collect()
    }

    fn shares_of(tags: &[(String, Facts)]) -> HashMap<String, Share> {
        shares(tags.iter().map(|(slot, facts)| (slot.as_str(), *facts)))
    }

    #[test]
    fn a_share_counts_the_general_tags_of_its_slot_a_group_holds() {
        let mut tags = slot("scenery:setting", 1, 30);
        tags.extend(slot("pose:posture", 6, 14));
        // no group holds them, or they are no general tags
        tags.push(("scenery:setting".into(), facts(false, false, Kind::General)));
        tags.push((
            "scenery:setting".into(),
            facts(true, false, Kind::Character),
        ));
        tags.push(("scenery:setting".into(), facts(false, true, Kind::Meta)));
        let shares = shares_of(&tags);
        assert_eq!(
            shares["scenery:setting"],
            Share {
                grouped: 31,
                restricted: 1
            }
        );
        assert_eq!(
            shares["pose:posture"],
            Share {
                grouped: 20,
                restricted: 6
            }
        );
        assert_eq!(shares.len(), 2);
    }

    #[test]
    fn a_slot_is_clear_below_the_share_set() {
        let mut tags = slot("scenery:setting", 1, 39);
        tags.extend(slot("pose:posture", 2, 18));
        tags.extend(slot("pose:gesture", 3, 17));
        let shares = shares_of(&tags);
        assert!(clear("scenery:setting", &shares, 0.05), "2.5%");
        assert!(!clear("pose:posture", &shares, 0.05), "10%");
        assert!(clear("pose:posture", &shares, 0.2), "10%");
        assert!(
            !clear("pose:gesture", &shares, 0.15),
            "15% is not below 15%"
        );
    }

    #[test]
    fn a_slot_of_too_few_tags_a_group_holds_is_not_clear() {
        let mut tags = slot("other:artist", 0, FEWEST - 1);
        tags.extend(slot("creature:animal", 0, FEWEST));
        let shares = shares_of(&tags);
        assert!(!clear("other:artist", &shares, 0.05));
        assert!(clear("creature:animal", &shares, 0.05));
        assert!(
            !clear("scenery:props", &shares, 0.05),
            "a slot no group places"
        );
    }

    #[test]
    fn the_slot_of_what_the_taxonomy_could_not_place_is_not_clear() {
        let tags = slot(UNCLASSIFIED, 0, 100);
        assert!(!clear(UNCLASSIFIED, &shares_of(&tags), 0.5));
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
