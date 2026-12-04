//! The restricted categories, in one place: which tags are kept out of sight while
//! `IMAGE_DESK_RESTRICTED_CATEGORIES` is off, and the views of the dictionary that every search,
//! list and tree of the desk reads it through.
//!
//! A tag is restricted when a restricted group of Danbooru's tag groups (named in `tags.yaml`)
//! holds it, and is then hidden. Danbooru's other groups place a tag outside them. A tag is
//! shown when its type says what it is (the name of a work, a character or an artist, a tag
//! about the picture file, or the user's own). A general one is judged by the share of
//! restricted tags among the general tags of its slot in the taxonomy that a group holds:
//!
//! - a strict slot, at `strict_share` or above, shows only those a group cleared for the slot
//!   holds;
//! - another slot shows those a group places, and, below `restricted_share`, those no group
//!   holds as well.
//!
//! Whatever its type, groups or slot, a tag is hidden when its name holds a restricted part: a
//! word between underscores most of whose general tags are restricted (`part_share`,
//! `part_fewest`), as a name that joins a restricted word to others tells what it shows.
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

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

/// What the groups tell of a tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// A restricted group holds it, whatever else does.
    Restricted,
    /// Another group places it.
    Placed,
    /// No group places it.
    Unplaced,
}

/// How a slot judges its general tags: see [`judged`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Slot {
    /// It shows those no group places as well: see [`clear`].
    Clear,
    /// It shows those a group places.
    #[default]
    Mixed,
    /// It shows only those a group cleared for it holds: see [`strict`].
    Strict,
}

/// What the sources tell of a tag that decides whether it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Facts {
    pub held: Held,
    pub kind: Kind,
    /// A group cleared for its slot holds it.
    pub cleared: bool,
    pub slot: Slot,
    /// Its name holds a restricted part: see [`marked`].
    pub marked: bool,
}

/// Whether the tag of `facts` is kept out of sight while the restricted categories are off.
#[must_use]
pub fn hidden(facts: Facts) -> bool {
    if facts.marked {
        return true;
    }
    match (facts.held, facts.kind, facts.slot) {
        (Held::Restricted, ..) | (Held::Unplaced, Kind::General, Slot::Mixed | Slot::Strict) => {
            true
        }
        (Held::Placed, Kind::General, Slot::Strict) => !facts.cleared,
        _ => false,
    }
}

/// The shares of restricted tags that tell how a slot is judged, which `tags.yaml` sets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// Below it, a slot shows the general tags no group holds (`restricted_share`).
    pub clear: f64,
    /// At it or above, a slot shows only the general tags a group cleared for it holds
    /// (`strict_share`).
    pub strict: f64,
    /// At it or above, a part of names is restricted (`part_share`)...
    pub part: f64,
    /// ...when this many general tags or more hold it (`part_fewest`).
    pub part_fewest: u32,
}

/// The parts of the name of a tag: its words between underscores, in lower case, each once.
#[must_use]
pub fn parts(name: &str) -> HashSet<String> {
    name.split('_')
        .filter(|part| !part.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// The restricted parts of names: of the general tags of `tags` (each its name and facts) whose
/// name holds the part, `limits.part_fewest` or more, of which `limits.part` or more are
/// restricted. A tag whose name holds one is hidden, whatever its type.
#[must_use]
pub fn marked<'a>(
    tags: impl IntoIterator<Item = (&'a str, Facts)>,
    limits: Limits,
) -> HashSet<String> {
    // each part: how many general tags hold it, and how many of them are restricted
    let mut held: HashMap<String, (u32, u32)> = HashMap::new();
    for (name, facts) in tags {
        if facts.kind != Kind::General {
            continue;
        }
        for part in parts(name) {
            let (all, restricted) = held.entry(part).or_default();
            *all += 1;
            *restricted += u32::from(facts.held == Held::Restricted);
        }
    }
    held.into_iter()
        .filter(|(_, (all, restricted))| {
            *all >= limits.part_fewest && f64::from(*restricted) >= limits.part * f64::from(*all)
        })
        .map(|(part, _)| part)
        .collect()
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
        if facts.kind != Kind::General || facts.held == Held::Unplaced {
            continue;
        }
        let share = shares.entry(slot.to_owned()).or_default();
        share.grouped += 1;
        share.restricted += u32::from(facts.held == Held::Restricted);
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

/// Whether the general tags of `slot` are shown only when a group cleared for the slot holds
/// them: `limit` or more of the general tags of the slot that a group holds are restricted.
/// However few they are, as a slot that holds few tags leans to hiding them.
#[must_use]
pub fn strict<S: std::hash::BuildHasher>(
    slot: &str,
    shares: &HashMap<String, Share, S>,
    limit: f64,
) -> bool {
    shares.get(slot).is_some_and(|share| {
        share.grouped > 0 && f64::from(share.restricted) >= limit * f64::from(share.grouped)
    })
}

/// How `slot` judges its general tags by `shares` and the `limits`: a slot both strict and clear
/// (by limits the wrong way round) is strict.
#[must_use]
pub fn judged<S: std::hash::BuildHasher>(
    slot: &str,
    shares: &HashMap<String, Share, S>,
    limits: Limits,
) -> Slot {
    if strict(slot, shares, limits.strict) {
        Slot::Strict
    } else if clear(slot, shares, limits.clear) {
        Slot::Clear
    } else {
        Slot::Mixed
    }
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
        let held = match (restricted, grouped) {
            (true, _) => Held::Restricted,
            (false, true) => Held::Placed,
            (false, false) => Held::Unplaced,
        };
        Facts {
            held,
            kind,
            cleared: false,
            slot: Slot::Mixed,
            marked: false,
        }
    }

    /// `facts` of a strict slot, `cleared` or not.
    fn strict_slot(facts: Facts, cleared: bool) -> Facts {
        Facts {
            slot: Slot::Strict,
            cleared,
            ..facts
        }
    }

    fn clear_slot(facts: Facts) -> Facts {
        Facts {
            slot: Slot::Clear,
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
    fn a_strict_slot_shows_the_general_tags_of_the_groups_cleared_for_it_alone() {
        assert!(
            hidden(strict_slot(facts(false, true, Kind::General), false)),
            "another group places it"
        );
        assert!(!hidden(strict_slot(
            facts(false, true, Kind::General),
            true
        )));
        assert!(
            hidden(strict_slot(facts(false, false, Kind::General), true)),
            "cleared, yet no group places it"
        );
        assert!(
            hidden(strict_slot(facts(true, true, Kind::General), true)),
            "a restricted group holds it as well"
        );
        for kind in [Kind::Character, Kind::Copyright, Kind::Artist, Kind::Meta] {
            assert!(
                !hidden(strict_slot(facts(false, false, kind), false)),
                "{kind:?} is told by its type"
            );
        }
    }

    #[test]
    fn a_tag_whose_name_holds_a_restricted_part_is_hidden_whatever_its_type_or_groups() {
        for kind in [
            Kind::General,
            Kind::Character,
            Kind::Copyright,
            Kind::Artist,
            Kind::Meta,
        ] {
            let marked = |facts: Facts| Facts {
                marked: true,
                ..facts
            };
            assert!(hidden(marked(facts(false, true, kind))), "{kind:?}");
            assert!(
                hidden(marked(clear_slot(facts(false, false, kind)))),
                "{kind:?}"
            );
            assert!(
                hidden(marked(strict_slot(facts(false, true, kind), true))),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn the_parts_of_a_name_are_its_words_between_underscores() {
        assert_eq!(
            parts("Sample_kept__thing_(sample)_thing"),
            HashSet::from(["sample", "kept", "thing", "(sample)"].map(str::to_owned))
        );
        assert!(parts("_").is_empty());
    }

    #[test]
    fn a_part_most_of_whose_general_tags_are_restricted_is_restricted() {
        let general = |restricted| facts(restricted, !restricted, Kind::General);
        let tags = [
            ("sample_kept", general(true)),
            ("kept_thing", general(true)),
            ("kept_lamp", general(false)),
            ("plain_lamp", general(false)),
            ("plain_view", general(false)),
            // no general tag: it counts for no share
            ("kept_hero", facts(false, false, Kind::Character)),
            ("plain_hero", facts(false, false, Kind::Character)),
        ];
        let limits = |part, part_fewest| Limits {
            clear: 0.05,
            strict: 0.35,
            part,
            part_fewest,
        };
        // kept: 2 of 3; sample and thing: 1 of 1; lamp: 0 of 2; plain: 0 of 2
        assert_eq!(
            marked(tags, limits(0.5, 3)),
            HashSet::from(["kept".to_owned()])
        );
        assert_eq!(
            marked(tags, limits(0.5, 1)),
            HashSet::from(["kept", "sample", "thing"].map(str::to_owned))
        );
        assert!(
            marked(tags, limits(0.7, 3)).is_empty(),
            "2 of 3 is below 70%"
        );
        assert!(
            marked(tags, limits(0.5, 4)).is_empty(),
            "3 tags are too few"
        );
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
    fn a_slot_is_strict_at_the_share_set_or_above() {
        let mut tags = slot("pose:posture", 7, 13);
        tags.extend(slot("pose:gesture", 6, 14));
        tags.extend(slot("pose:camera", 1, 1));
        tags.extend(slot("scenery:setting", 0, 40));
        let shares = shares_of(&tags);
        assert!(strict("pose:posture", &shares, 0.35), "35% is 35%");
        assert!(!strict("pose:gesture", &shares, 0.35), "30%");
        assert!(strict("pose:camera", &shares, 0.35), "however few");
        assert!(!strict("scenery:setting", &shares, 0.35));
        assert!(
            !strict("scenery:props", &shares, 0.35),
            "a slot no group places"
        );
    }

    #[test]
    fn a_slot_is_judged_strict_before_clear() {
        let mut tags = slot("pose:posture", 7, 13);
        tags.extend(slot("pose:gesture", 2, 18));
        tags.extend(slot("scenery:setting", 0, 40));
        let shares = shares_of(&tags);
        let limits = Limits {
            clear: 0.05,
            strict: 0.35,
            part: 0.5,
            part_fewest: 5,
        };
        assert_eq!(judged("pose:posture", &shares, limits), Slot::Strict);
        assert_eq!(judged("pose:gesture", &shares, limits), Slot::Mixed);
        assert_eq!(judged("scenery:setting", &shares, limits), Slot::Clear);
        let backwards = Limits {
            clear: 0.5,
            strict: 0.3,
            ..limits
        };
        assert_eq!(judged("pose:posture", &shares, backwards), Slot::Strict);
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
