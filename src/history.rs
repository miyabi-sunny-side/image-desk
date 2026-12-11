//! The history of the prompts: each gacha asked for adds its prompts as they were written, with
//! the model and what it was asked with, when it is asked for, and each edit its prompt, with
//! the pictures it was made from. A prompt used again for the same kind is the same entry, which
//! keeps what it was used with last. An entry outlasts its gacha or its edit.
use rusqlite::{Connection, Row, params, params_from_iter};
use serde::Serialize;

use std::fmt::Write as _;

use crate::orders::{ControlNetSlot, Recipe};
use crate::prompt;
use crate::store::Made;

/// What makes two prompts the same: their items, each with its text (its spaces evened out) and
/// its weight, and the line breaks between them. Spaces around the items, empty items and a
/// line break at the end make no difference; case does.
#[must_use]
pub fn key(positive: &str, negative: &str) -> String {
    format!("{}{PROMPT}{}", side(positive), side(negative))
}

/// What the signs of a key stand for: the end of an item, a line break after one, a weight,
/// the end of the positive prompt, and the beginning of the key of an edit. No prompt holds
/// them.
const ITEM: char = '\u{1}';
const BREAK: char = '\u{2}';
const WEIGHT: char = '\u{3}';
const PROMPT: char = '\u{4}';
const EDIT: char = '\u{5}';

/// The key of the prompts of an entry of `kind`: an edit's is told apart from a gacha's.
fn key_of(kind: Made, positive: &str, negative: &str) -> String {
    let key = key(positive, negative);
    if kind == Made::Edit {
        format!("{EDIT}{key}")
    } else {
        key
    }
}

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

/// A gacha or an edit as the history keeps it.
struct Use {
    kind: Made,
    /// The pictures an edit was made from.
    inputs: Vec<i64>,
    positive: String,
    negative: String,
    model: String,
    width: u32,
    height: u32,
    count: u32,
    seed: u64,
    /// The order: the gacha or the edit.
    gacha: i64,
    at: i64,
}

/// Adds the gacha or the edit of `asked` to the history: to the entry of its prompts, if there
/// is one.
fn add(conn: &Connection, asked: &Use) -> rusqlite::Result<()> {
    let inputs = (!asked.inputs.is_empty())
        .then(|| serde_json::to_string(&asked.inputs).unwrap_or_default());
    conn.prepare_cached(
        "INSERT INTO prompt_history (key, positive, negative, haystack, model, width, height, \
         count, seed, gacha, uses, first_used, last_used, kind, inputs) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 1, ?11, ?11, ?12, ?13) \
         ON CONFLICT (key) DO UPDATE SET positive = excluded.positive, \
         negative = excluded.negative, haystack = excluded.haystack, model = excluded.model, \
         width = excluded.width, height = excluded.height, count = excluded.count, \
         seed = excluded.seed, gacha = excluded.gacha, uses = uses + 1, \
         last_used = excluded.last_used, inputs = excluded.inputs",
    )?
    .execute(params![
        key_of(asked.kind, &asked.positive, &asked.negative),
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
        if asked.kind == Made::Edit {
            "edit"
        } else {
            "gacha"
        },
        inputs,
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
#[derive(Debug, Clone, PartialEq, Serialize)]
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
    /// Whether it was asked for as a gacha or as an edit.
    pub kind: Made,
    /// The edit it was asked for last, while it is there.
    pub edit: Option<i64>,
    /// The pictures an edit was made from last.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<i64>,
    /// Strength (denoise) of the linked order when it is an inpaint or img2img order.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strength: Option<f64>,
    /// Whether the linked strength-based order was masked (`true` = inpaint, `false` = img2img).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub masked: Option<bool>,
    /// `ControlNet` slots of the linked order, while the order is still there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controlnets: Vec<ControlNetSlot>,
}

/// Adds the prompts of gacha or edit `gacha`, asked for at `now` with `recipe` and `seeds`, to
/// the history.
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
            kind: if recipe.gacha.is_some() {
                Made::Gacha
            } else {
                Made::Edit
            },
            inputs: recipe.inputs.clone(),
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
                kind: Made::Gacha,
                inputs: Vec::new(),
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

/// The entries that hold every word of `query`, of `kind` alone when it is given, the last used
/// first, from the `offset`th on, at most `limit`.
///
/// # Errors
///
/// When the database fails.
pub fn search(
    conn: &Connection,
    query: &str,
    kind: Option<Made>,
    offset: u32,
    limit: u32,
) -> rusqlite::Result<Vec<Entry>> {
    let words = words(query);
    let mut holds = (1..=words.len()).fold(String::new(), |mut holds, at| {
        let _ = write!(holds, " AND instr(h.haystack, ?{at}) > 0");
        holds
    });
    match kind {
        Some(Made::Edit) => holds.push_str(" AND h.kind = 'edit'"),
        Some(_) => holds.push_str(" AND h.kind = 'gacha'"),
        None => {}
    }
    let mut found = conn.prepare(&format!(
        "SELECT h.id, h.positive, h.negative, h.model, h.width, h.height, h.count, h.seed, \
         h.uses, h.first_used, h.last_used, h.gacha, h.kind, h.inputs, \
         o.strength, \
         EXISTS (SELECT 1 FROM order_masks m WHERE m.order_id = o.id) AS masked, \
         (SELECT json_group_array(json_object(\
          'controlnet', controlnet, 'mode', mode, 'image_id', image_id, \
          'strength', strength, 'start_percent', start_percent, 'end_percent', end_percent)) \
          FROM (SELECT controlnet, mode, image_id, strength, start_percent, end_percent \
          FROM order_controlnets WHERE order_id = o.id ORDER BY position)) AS controlnets, \
         (SELECT j.id FROM jobs j WHERE j.order_id = h.gacha AND j.kind = 'final' \
          AND j.state = 'done' ORDER BY j.id DESC LIMIT 1) AS final_id, \
         (SELECT j.id FROM jobs j WHERE j.order_id = h.gacha AND j.kind = 'draft' \
          AND j.state = 'done' ORDER BY j.id LIMIT 1) AS draft_id \
         FROM prompt_history h LEFT JOIN orders o ON o.id = h.gacha WHERE 1{holds} \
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
    let edit = row.get::<_, String>("kind")? == "edit";
    let order: Option<i64> = row.get("gacha")?;
    let inputs = match row.get::<_, Option<String>>("inputs")? {
        Some(text) => serde_json::from_str(&text).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        })?,
        None => Vec::new(),
    };
    let strength: Option<f64> = row.get("strength")?;
    let masked = strength.map(|_| row.get::<_, bool>("masked")).transpose()?;
    let controlnets: Vec<ControlNetSlot> = match row.get::<_, Option<String>>("controlnets")? {
        Some(text) => serde_json::from_str(&text).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                0,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        })?,
        None => Vec::new(),
    };
    Ok(Entry {
        kind: if edit { Made::Edit } else { Made::Gacha },
        edit: order.filter(|_| edit),
        inputs,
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
        gacha: order.filter(|_| !edit),
        picture,
        strength,
        masked,
        controlnets,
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
    use crate::store::{self, Made};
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
            family: Some(Family::Anima),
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
            strength: None,
            masked: None,
            tool: None,
            tool_options: crate::orders::ToolOptions::default(),
            edit_options: crate::orders::EditOptions::default(),
            controlnets: Vec::new(),
        }
    }

    /// Asks for a gacha of `recipe` with `seeds` at `now`, which records it.
    fn ask(conn: &mut Connection, recipe: &Recipe, seeds: &[u64], now: i64) -> i64 {
        store::add_gacha(conn, recipe, seeds, now).unwrap()
    }

    fn found(conn: &Connection, query: &str) -> Vec<String> {
        search(conn, query, None, 0, 50)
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
        let entries = search(&conn, "", None, 0, 10).unwrap();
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
                kind: Made::Gacha,
                edit: None,
                inputs: Vec::new(),
                strength: None,
                masked: None,
                controlnets: Vec::new(),
            }]
        );
    }

    /// The recipe of an edit of `inputs` as `prompt` tells.
    fn edit_recipe(prompt: &str, inputs: Vec<i64>) -> Recipe {
        Recipe {
            positive: prompt.into(),
            negative: String::new(),
            sent: Prompts {
                positive: prompt.into(),
                negative: String::new(),
            },
            family: Some(Family::PH3Image),
            gacha: None,
            inputs,
            ..recipe("editor", prompt, "", 1024)
        }
    }

    /// An entry as it is told: its kind, its gacha, its edit, its pictures, its count and its
    /// first seed.
    type Told = (Made, Option<i64>, Option<i64>, Vec<i64>, u32, u64);

    #[test]
    fn an_edit_is_an_entry_of_its_own_kind_with_the_pictures_it_was_made_from_last() {
        let mut conn = db::memory();
        let gacha = ask(
            &mut conn,
            &recipe("one", "a lighthouse", "", 832),
            &[7],
            100,
        );
        let first = store::import(&mut conn, "a.png", (64, 64), 110).unwrap();
        let edit = store::add_edit(
            &mut conn,
            &edit_recipe("a lighthouse", vec![first]),
            &[5, 6],
            120,
        )
        .unwrap();
        let entries = search(&conn, "", None, 0, 10).unwrap();
        let told: Vec<Told> = entries
            .iter()
            .map(|entry| {
                (
                    entry.kind,
                    entry.gacha,
                    entry.edit,
                    entry.inputs.clone(),
                    entry.count,
                    entry.seed,
                )
            })
            .collect();
        assert_eq!(
            told,
            [
                (Made::Edit, None, Some(edit), vec![first], 2, 5),
                (Made::Gacha, Some(gacha), None, Vec::new(), 1, 7),
            ],
            "the same words asked for as a gacha and as an edit are two entries"
        );
        let second = store::import(&mut conn, "b.png", (64, 64), 130).unwrap();
        store::add_edit(
            &mut conn,
            &edit_recipe("a  lighthouse", vec![second, first]),
            &[9],
            140,
        )
        .unwrap();
        let edits = search(&conn, "lighthouse", Some(Made::Edit), 0, 10).unwrap();
        assert_eq!(
            (
                edits.len(),
                edits[0].uses,
                &edits[0].inputs,
                edits[0].last_used
            ),
            (1, 2, &vec![second, first], 140)
        );
        let gachas = search(&conn, "", Some(Made::Gacha), 0, 10).unwrap();
        assert_eq!(gachas.len(), 1);
        let told = serde_json::to_value(&edits[0]).unwrap();
        assert_eq!(
            (&told["kind"], &told["inputs"]),
            (
                &serde_json::json!("edit"),
                &serde_json::json!([second, first])
            )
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
        let entries = search(&conn, "", None, 0, 10).unwrap();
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
        let page: Vec<String> = search(&conn, "", None, 1, 1)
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
        let picture = |conn: &Connection| search(conn, "", None, 0, 1).unwrap()[0].picture.clone();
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
        let entry = &search(&conn, "", None, 0, 1).unwrap()[0];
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
        let id = search(&conn, "", None, 0, 1).unwrap()[0].id;
        assert!(delete(&conn, id).unwrap());
        assert!(search(&conn, "", None, 0, 1).unwrap().is_empty());
        assert!(!delete(&conn, id).unwrap());
        ask(
            &mut conn,
            &recipe("one", "a lighthouse", "", 832),
            &[1],
            200,
        );
        assert_eq!(
            search(&conn, "", None, 0, 1).unwrap()[0].uses,
            1,
            "begun anew"
        );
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
        let entries = search(&conn, "", None, 0, 10).unwrap();
        assert_eq!(entries.len(), 1);
        let entry = &entries[0];
        assert_eq!(
            (entry.uses, entry.first_used, entry.last_used),
            (2, 100, 200)
        );
        assert_eq!((entry.model.as_str(), entry.gacha), ("two", Some(second)));
        assert_eq!(settle(&mut conn).unwrap(), 0, "once");
    }

    #[test]
    fn img2img_history_preserves_strength_masked_false_and_controlnets() {
        let mut conn = db::memory();
        let src = store::import(&mut conn, "src.png", (832, 1216), 100).unwrap();
        let (cn_img, _) = store::add_control_image(&conn, "abc123", (832, 1216), 100).unwrap();
        let slot = ControlNetSlot {
            controlnet: "sdxl-union".into(),
            mode: image_desk_catalog::ControlNetType::Openpose,
            image_id: cn_img.id,
            strength: 0.9,
            start_percent: 0.0,
            end_percent: 0.8,
        };
        let img2img_recipe = Recipe {
            model: "xl-one".into(),
            family: Some(Family::Sdxl),
            positive: "1girl, smile".into(),
            negative: "lowres, blurry".into(),
            sent: Prompts {
                positive: "1girl, smile".into(),
                negative: "lowres, blurry".into(),
            },
            gacha: None,
            inputs: vec![src],
            strength: Some(0.55),
            masked: Some(false),
            controlnets: vec![slot.clone()],
            ..recipe("xl-one", "1girl, smile", "lowres, blurry", 832)
        };
        store::add_edit(&mut conn, &img2img_recipe, &[42], 200).unwrap();

        let entries = search(&conn, "", Some(Made::Edit), 0, 10).unwrap();
        assert_eq!(entries.len(), 1);
        let entry = &entries[0];
        assert_eq!(entry.model, "xl-one");
        assert_eq!(entry.positive, "1girl, smile");
        assert_eq!(entry.negative, "lowres, blurry");
        assert_eq!(entry.inputs, vec![src]);
        assert_eq!(entry.strength, Some(0.55));
        assert_eq!(entry.masked, Some(false));
        assert_eq!(entry.controlnets, vec![slot]);

        let encoded = serde_json::to_value(entry).unwrap();
        assert_eq!(encoded["masked"], serde_json::json!(false));
        assert_eq!(encoded["strength"], serde_json::json!(0.55));
        assert_eq!(encoded["controlnets"][0]["controlnet"], "sdxl-union");
    }
}
