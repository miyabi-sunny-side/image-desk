//! The history of the prompts: each gacha asked for adds its prompts as they were written, with
//! the model and what it was asked with, when it is asked for. A prompt used again is the same
//! entry, which keeps what it was used with last. An entry outlasts its gacha.
use rusqlite::{Connection, Row, params, params_from_iter};
use serde::Serialize;

use std::fmt::Write as _;

use crate::orders::Recipe;
use crate::prompt;

/// What makes two prompts the same: their items, each with its text (its spaces evened out) and
/// its weight, and the line breaks between them. Spaces around the items, empty items and a
/// line break at the end make no difference; case does.
#[must_use]
pub fn key(positive: &str, negative: &str) -> String {
    format!("{}{PROMPT}{}", side(positive), side(negative))
}

/// What the signs of a key stand for: the end of an item, a line break after one, a weight
/// and the end of the positive prompt. No prompt holds them.
const ITEM: char = '\u{1}';
const BREAK: char = '\u{2}';
const WEIGHT: char = '\u{3}';
const PROMPT: char = '\u{4}';

/// The key of one prompt.
fn side(prompt: &str) -> String {
    let raws = prompt::parse(prompt);
    let last = raws.len().saturating_sub(1);
    let mut key = String::new();
    for (at, raw) in raws.iter().enumerate() {
        let mut words = raw.text.split_whitespace();
        if let Some(first) = words.next() {
            key.push_str(first);
            for word in words {
                key.push(' ');
                key.push_str(word);
            }
        }
        if (raw.weight - 1.0).abs() > 1e-9 {
            key.push(WEIGHT);
            let _ = write!(key, "{:.3}", raw.weight);
        }
        key.push(if raw.newline && at != last {
            BREAK
        } else {
            ITEM
        });
    }
    key
}

/// The words of `query`, which an entry found holds every one of: in lowercase, each once.
#[must_use]
pub fn words(query: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for word in query.split_whitespace() {
        let word = word.to_lowercase();
        if !words.contains(&word) {
            words.push(word);
        }
    }
    words
}

/// What is searched of an entry of `positive` and `negative`.
fn haystack(positive: &str, negative: &str) -> String {
    format!("{}\n{}", positive.to_lowercase(), negative.to_lowercase())
}

/// A gacha as the history keeps it.
struct Use {
    positive: String,
    negative: String,
    model: String,
    width: u32,
    height: u32,
    count: u32,
    seed: u64,
    gacha: i64,
    at: i64,
}

/// Adds the gacha of `asked` to the history: to the entry of its prompts, if there is one.
fn add(conn: &Connection, asked: &Use) -> rusqlite::Result<()> {
    conn.prepare_cached(
        "INSERT INTO prompt_history (key, positive, negative, haystack, model, width, height, \
         count, seed, gacha, uses, first_used, last_used) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1, ?11, ?11) \
         ON CONFLICT (key) DO UPDATE SET positive = excluded.positive, \
         negative = excluded.negative, haystack = excluded.haystack, model = excluded.model, \
         width = excluded.width, height = excluded.height, count = excluded.count, \
         seed = excluded.seed, gacha = excluded.gacha, uses = uses + 1, \
         last_used = excluded.last_used",
    )?
    .execute(params![
        key(&asked.positive, &asked.negative),
        asked.positive,
        asked.negative,
        haystack(&asked.positive, &asked.negative),
        asked.model,
        asked.width,
        asked.height,
        asked.count,
        asked.seed.cast_signed(),
        asked.gacha,
        asked.at,
    ])?;
    Ok(())
}

/// A picture of the gacha of an entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Picture {
    /// `final` or `candidate`.
    pub kind: &'static str,
    pub id: i64,
    /// Where the small picture is.
    pub url: String,
}

/// An entry of the history.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub id: i64,
    pub positive: String,
    pub negative: String,
    /// The model, the size, how many candidates and the first seed it was used with last.
    pub model: String,
    pub width: u32,
    pub height: u32,
    pub count: u32,
    pub seed: u64,
    /// How many gachas were asked for with it, and when the first and the last were: Unix time
    /// in milliseconds.
    pub uses: u32,
    pub first_used: i64,
    pub last_used: i64,
    /// The gacha it was asked for last, while it is there, and its picture: its finished
    /// picture drawn last, or else its first candidate drawn.
    pub gacha: Option<i64>,
    pub picture: Option<Picture>,
}

/// Adds the prompts of gacha `gacha`, asked for at `now` with `recipe` and `seeds`, to the
/// history.
///
/// # Errors
///
/// When the database fails.
pub fn record(
    conn: &Connection,
    recipe: &Recipe,
    seeds: &[u64],
    gacha: i64,
    now: i64,
) -> rusqlite::Result<()> {
    add(
        conn,
        &Use {
            positive: recipe.positive.clone(),
            negative: recipe.negative.clone(),
            model: recipe.model.clone(),
            width: recipe.settings.width,
            height: recipe.settings.height,
            count: u32::try_from(seeds.len()).unwrap_or(u32::MAX),
            seed: seeds.first().copied().unwrap_or_default(),
            gacha,
            at: now,
        },
    )
}

/// Adds the gachas waiting to join the history (those of an earlier build) to it, the first
/// asked for first. Answers how many joined.
///
/// # Errors
///
/// When the database fails.
pub fn settle(conn: &mut Connection) -> rusqlite::Result<usize> {
    let tx = conn.transaction()?;
    let waiting: Vec<Use> = tx
        .prepare(
            "SELECT o.id, o.positive, o.negative, o.model, o.width, o.height, o.created, \
             (SELECT count(*) FROM jobs j WHERE j.order_id = o.id AND j.kind = 'draft'), \
             (SELECT j.seed FROM jobs j WHERE j.order_id = o.id AND j.kind = 'draft' \
              ORDER BY j.id LIMIT 1) \
             FROM prompt_history_pending p JOIN orders o ON o.id = p.gacha \
             ORDER BY o.created, o.id",
        )?
        .query_map([], |row| {
            Ok(Use {
                gacha: row.get(0)?,
                positive: row.get(1)?,
                negative: row.get(2)?,
                model: row.get(3)?,
                width: row.get(4)?,
                height: row.get(5)?,
                at: row.get(6)?,
                count: row.get(7)?,
                seed: row
                    .get::<_, Option<i64>>(8)?
                    .unwrap_or_default()
                    .cast_unsigned(),
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    for asked in &waiting {
        add(&tx, asked)?;
    }
    tx.execute("DELETE FROM prompt_history_pending", [])?;
    tx.commit()?;
    Ok(waiting.len())
}

/// The entries that hold every word of `query`, the last used first, from the `offset`th on, at
/// most `limit`.
///
/// # Errors
///
/// When the database fails.
pub fn search(
    conn: &Connection,
    query: &str,
    offset: u32,
    limit: u32,
) -> rusqlite::Result<Vec<Entry>> {
    let words = words(query);
    let holds = (1..=words.len()).fold(String::new(), |mut holds, at| {
        let _ = write!(holds, " AND instr(h.haystack, ?{at}) > 0");
        holds
    });
    let mut found = conn.prepare(&format!(
        "SELECT h.id, h.positive, h.negative, h.model, h.width, h.height, h.count, h.seed, \
         h.uses, h.first_used, h.last_used, h.gacha, \
         (SELECT j.id FROM jobs j WHERE j.order_id = h.gacha AND j.kind = 'final' \
          AND j.state = 'done' ORDER BY j.id DESC LIMIT 1) AS final_id, \
         (SELECT j.id FROM jobs j WHERE j.order_id = h.gacha AND j.kind = 'draft' \
          AND j.state = 'done' ORDER BY j.id LIMIT 1) AS draft_id \
         FROM prompt_history h WHERE 1{holds} \
         ORDER BY h.last_used DESC, h.id DESC LIMIT {limit} OFFSET {offset}"
    ))?;
    let entries = found
        .query_map(params_from_iter(&words), entry)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(entries)
}

/// An entry of the history as [`search`] reads it.
fn entry(row: &Row) -> rusqlite::Result<Entry> {
    let picture = match (
        row.get::<_, Option<i64>>("final_id")?,
        row.get::<_, Option<i64>>("draft_id")?,
    ) {
        (Some(id), _) => Some(Picture {
            kind: "final",
            id,
            url: format!("/api/finals/{id}/small"),
        }),
        (None, Some(id)) => Some(Picture {
            kind: "candidate",
            id,
            url: format!("/api/candidates/{id}/picture"),
        }),
        (None, None) => None,
    };
    Ok(Entry {
        id: row.get("id")?,
        positive: row.get("positive")?,
        negative: row.get("negative")?,
        model: row.get("model")?,
        width: row.get("width")?,
        height: row.get("height")?,
        count: row.get("count")?,
        seed: row.get::<_, i64>("seed")?.cast_unsigned(),
        uses: row.get("uses")?,
        first_used: row.get("first_used")?,
        last_used: row.get("last_used")?,
        gacha: row.get("gacha")?,
        picture,
    })
}

/// Removes entry `id`; answers whether it was there.
///
/// # Errors
///
/// When the database fails.
pub fn delete(conn: &Connection, id: i64) -> rusqlite::Result<bool> {
    Ok(conn.execute("DELETE FROM prompt_history WHERE id = ?1", [id])? == 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::orders::Prompts;
    use crate::store;
    use image_desk_catalog::{Family, Gacha, Settings};

    #[test]
    fn spaces_empty_items_and_a_last_line_break_make_no_other_prompt() {
        let one = key("red hair, smile", "blurry");
        for same in [
            "red hair,smile",
            "  red hair ,  smile  ",
            "red  hair, smile,",
            "red hair, smile\n",
            ", red hair,, smile",
        ] {
            assert_eq!(key(same, "blurry"), one, "{same:?}");
        }
        assert_eq!(
            key("(red hair), smile", ""),
            key("(red hair:1.1), smile", "")
        );
    }

    #[test]
    fn other_items_weights_breaks_case_or_negatives_are_other_prompts() {
        let one = key("red hair, smile", "blurry");
        for other in [
            "red hair",
            "smile, red hair",
            "(red hair:1.2), smile",
            "red hair\nsmile",
            "Red hair, smile",
            "red hair smile",
            r"red hair\, smile",
        ] {
            assert_ne!(key(other, "blurry"), one, "{other:?}");
        }
        assert_ne!(key("red hair, smile", ""), one, "the negative");
        assert_ne!(
            key("a", "b"),
            key("a, b", ""),
            "a prompt does not run into the other"
        );
    }

    #[test]
    fn a_query_is_its_words_in_lowercase_each_once() {
        assert_eq!(words("  Red  hair\tsmile red "), ["red", "hair", "smile"]);
        assert_eq!(words("赤髪 　笑顔"), ["赤髪", "笑顔"]);
        assert!(words(" \n ").is_empty());
    }

    fn recipe(model: &str, positive: &str, negative: &str, width: u32) -> Recipe {
        Recipe {
            model: model.into(),
            family: Family::Anima,
            positive: positive.into(),
            negative: negative.into(),
            sent: Prompts {
                positive: positive.into(),
                negative: negative.into(),
            },
            loras: Vec::new(),
            settings: Settings {
                width,
                height: 1216,
                steps: 10,
                cfg: 1.0,
                sampler: "euler".into(),
                scheduler: "simple".into(),
            },
            gacha: Some(Gacha { cut: 0.4 }),
            inputs: Vec::new(),
        }
    }

    /// Asks for a gacha of `recipe` with `seeds` at `now`, which records it.
    fn ask(conn: &mut Connection, recipe: &Recipe, seeds: &[u64], now: i64) -> i64 {
        store::add_gacha(conn, recipe, seeds, now).unwrap()
    }

    fn found(conn: &Connection, query: &str) -> Vec<String> {
        search(conn, query, 0, 50)
            .unwrap()
            .into_iter()
            .map(|entry| entry.positive)
            .collect()
    }

    #[test]
    fn a_gacha_asked_for_is_recorded_then_with_what_it_was_asked_with() {
        let mut conn = db::memory();
        let gacha = ask(
            &mut conn,
            &recipe("one", "a lighthouse", "blurry", 832),
            &[7, 8, 9],
            100,
        );
        let entries = search(&conn, "", 0, 10).unwrap();
        assert_eq!(
            entries,
            [Entry {
                id: entries[0].id,
                positive: "a lighthouse".into(),
                negative: "blurry".into(),
                model: "one".into(),
                width: 832,
                height: 1216,
                count: 3,
                seed: 7,
                uses: 1,
                first_used: 100,
                last_used: 100,
                gacha: Some(gacha),
                picture: None,
            }]
        );
    }

    #[test]
    fn a_prompt_used_again_is_one_entry_with_what_it_was_used_with_last() {
        let mut conn = db::memory();
        ask(
            &mut conn,
            &recipe("one", "red hair, smile", "", 832),
            &[1],
            100,
        );
        ask(
            &mut conn,
            &recipe("two", "a lighthouse", "", 832),
            &[2],
            200,
        );
        let last = ask(
            &mut conn,
            &recipe("three", "red hair,smile\n", "", 1024),
            &[5, 6],
            300,
        );
        let entries = search(&conn, "", 0, 10).unwrap();
        assert_eq!(entries.len(), 2);
        let again = &entries[0];
        assert_eq!(again.positive, "red hair,smile\n", "as it was written last");
        assert_eq!(
            (again.model.as_str(), again.width, again.count, again.seed),
            ("three", 1024, 2, 5)
        );
        assert_eq!(
            (again.uses, again.first_used, again.last_used),
            (2, 100, 300)
        );
        assert_eq!(again.gacha, Some(last));
        assert_eq!(entries[1].positive, "a lighthouse", "the last used first");
    }

    #[test]
    fn an_entry_is_found_by_all_the_words_it_holds_in_either_prompt() {
        let mut conn = db::memory();
        ask(
            &mut conn,
            &recipe("one", "Red hair, smile", "blurry", 832),
            &[1],
            100,
        );
        ask(
            &mut conn,
            &recipe("one", "red ribbon, 赤い服", "", 832),
            &[1],
            200,
        );
        ask(
            &mut conn,
            &recipe("one", "a lighthouse", "", 832),
            &[1],
            300,
        );
        assert_eq!(
            found(&conn, "red"),
            ["red ribbon, 赤い服", "Red hair, smile"]
        );
        assert_eq!(found(&conn, "RED hair"), ["Red hair, smile"]);
        assert_eq!(
            found(&conn, "smile blurry"),
            ["Red hair, smile"],
            "the negative as well"
        );
        assert_eq!(found(&conn, "赤い"), ["red ribbon, 赤い服"]);
        assert!(found(&conn, "red cat").is_empty());
        assert_eq!(found(&conn, " ").len(), 3);
        let page: Vec<String> = search(&conn, "", 1, 1)
            .unwrap()
            .into_iter()
            .map(|entry| entry.positive)
            .collect();
        assert_eq!(page, ["red ribbon, 赤い服"]);
    }

    #[test]
    fn a_word_with_the_signs_of_sql_patterns_is_looked_for_as_written() {
        let mut conn = db::memory();
        ask(
            &mut conn,
            &recipe("one", "100% cotton_shirt", "", 832),
            &[1],
            100,
        );
        ask(
            &mut conn,
            &recipe("one", "cotton shirt", "", 832),
            &[1],
            200,
        );
        assert_eq!(found(&conn, "100%"), ["100% cotton_shirt"]);
        assert_eq!(found(&conn, "cotton_"), ["100% cotton_shirt"]);
    }

    #[test]
    fn the_picture_of_an_entry_is_its_finished_picture_or_its_first_candidate_drawn() {
        let mut conn = db::memory();
        let gacha = ask(
            &mut conn,
            &recipe("one", "a lighthouse", "", 832),
            &[1, 2, 3],
            100,
        );
        let ids = store::candidates(&conn, gacha).unwrap();
        let picture = |conn: &Connection| search(conn, "", 0, 1).unwrap()[0].picture.clone();
        assert_eq!(picture(&conn), None, "nothing drawn yet");
        let draw = |conn: &Connection, id| {
            assert!(store::start(conn, id, 1).unwrap());
            assert!(store::finish(conn, id, Ok(()), 2).unwrap());
        };
        draw(&conn, ids[2]);
        draw(&conn, ids[1]);
        assert_eq!(
            picture(&conn),
            Some(Picture {
                kind: "candidate",
                id: ids[1],
                url: format!("/api/candidates/{}/picture", ids[1]),
            })
        );
        let (finished, _) = store::add_final(&mut conn, ids[2], 3).unwrap();
        assert_eq!(
            picture(&conn).map(|p| p.kind),
            Some("candidate"),
            "not drawn yet"
        );
        draw(&conn, finished);
        assert_eq!(
            picture(&conn),
            Some(Picture {
                kind: "final",
                id: finished,
                url: format!("/api/finals/{finished}/small"),
            })
        );
        // the gacha deleted, its finished picture stays
        store::delete(&mut conn, &ids).unwrap();
        assert_eq!(picture(&conn).map(|p| p.kind), Some("final"));
        store::delete(&mut conn, &[finished]).unwrap();
        let entry = &search(&conn, "", 0, 1).unwrap()[0];
        assert_eq!(
            (entry.gacha, &entry.picture),
            (None, &None),
            "the entry outlasts it"
        );
    }

    #[test]
    fn an_entry_is_deleted_by_its_id() {
        let mut conn = db::memory();
        ask(
            &mut conn,
            &recipe("one", "a lighthouse", "", 832),
            &[1],
            100,
        );
        let id = search(&conn, "", 0, 1).unwrap()[0].id;
        assert!(delete(&conn, id).unwrap());
        assert!(search(&conn, "", 0, 1).unwrap().is_empty());
        assert!(!delete(&conn, id).unwrap());
        ask(
            &mut conn,
            &recipe("one", "a lighthouse", "", 832),
            &[1],
            200,
        );
        assert_eq!(search(&conn, "", 0, 1).unwrap()[0].uses, 1, "begun anew");
    }

    #[test]
    fn the_gachas_waiting_to_join_join_in_the_order_they_were_asked_for() {
        let mut conn = db::memory();
        let first = ask(&mut conn, &recipe("one", "red hair", "", 832), &[1], 100);
        let second = ask(&mut conn, &recipe("two", "red hair ,", "", 1024), &[2], 200);
        // as a database of an earlier build has them: asked for, and not in the history
        conn.execute_batch("DELETE FROM prompt_history").unwrap();
        conn.execute(
            "INSERT INTO prompt_history_pending (gacha) VALUES (?1), (?2)",
            params![second, first],
        )
        .unwrap();
        assert_eq!(settle(&mut conn).unwrap(), 2);
        let entries = search(&conn, "", 0, 10).unwrap();
        assert_eq!(entries.len(), 1);
        let entry = &entries[0];
        assert_eq!(
            (entry.uses, entry.first_used, entry.last_used),
            (2, 100, 200)
        );
        assert_eq!((entry.model.as_str(), entry.gacha), ("two", Some(second)));
        assert_eq!(settle(&mut conn).unwrap(), 0, "once");
    }
}
