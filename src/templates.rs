//! The user's templates of edits: an edit kept under a name (and a reading in kana, if the user
//! gives one), to be applied to a picture of the shelf, which becomes its first picture. A
//! template is of a model that edits pictures, with its instruction, the pictures of the shelf
//! it takes after the one it is applied to (its references) and how many pictures it makes; or
//! of a tool (an upscale, a cutout). A picture a template takes is not deleted while the
//! template is there.
use image_desk_catalog::{Catalog, Operation};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::orders::{EDIT_COUNT_MAX, EditOptions, most_pictures};
use crate::queue::{Kind, State};
use crate::store::Refused;

type Result<T> = std::result::Result<T, Refused>;

/// The longest name of a template or a flow, in characters.
pub const NAME_MOST: usize = 100;

/// A template, as it is kept and told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Template {
    pub id: i64,
    pub name: String,
    pub reading: Option<String>,
    /// The model that edits, for a template of a model.
    pub model: Option<String>,
    /// Its instruction: empty for a tool.
    pub prompt: String,
    /// The pictures of the shelf it takes after the one it is applied to, in their order.
    pub references: Vec<i64>,
    /// How many pictures it makes: 1 for a tool.
    pub count: u32,
    /// What a template of a tool does.
    pub tool: Option<Operation>,
    /// The tool it is done by: the first that does it, of those whose files ComfyUI has, when
    /// none.
    pub tool_id: Option<String>,
    /// Optional family-specific edit options (e.g. Ideogram 4.6 Magic Prompt / Snapback).
    #[serde(default, skip_serializing_if = "EditOptions::is_empty")]
    pub edit_options: EditOptions,
    /// When it was made and changed last: Unix time in milliseconds.
    pub created: i64,
    pub updated: i64,
}

/// A template as the user gives it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Given {
    pub name: String,
    #[serde(default)]
    pub reading: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub references: Vec<i64>,
    #[serde(default)]
    pub count: Option<u32>,
    #[serde(default)]
    pub tool: Option<Operation>,
    #[serde(default)]
    pub tool_id: Option<String>,
    #[serde(default)]
    pub magic_prompt: Option<bool>,
    #[serde(default)]
    pub snapback: Option<bool>,
}

/// A template as it is kept, its name named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checked {
    pub name: String,
    pub folded: String,
    pub reading: Option<String>,
    pub model: Option<String>,
    pub prompt: String,
    pub references: Vec<i64>,
    pub count: u32,
    pub tool: Option<Operation>,
    pub tool_id: Option<String>,
    pub edit_options: EditOptions,
}

/// The name `name` read `reading` as a template or a flow keeps it.
///
/// # Errors
///
/// Tells why the name or the reading will not do.
pub fn named(
    name: &str,
    reading: Option<&str>,
) -> std::result::Result<crate::tags::sets::Named, String> {
    let named =
        crate::tags::sets::named(name, reading, "name").map_err(|refused| match refused {
            crate::tags::lookup::Refused::Bad(why)
            | crate::tags::lookup::Refused::NotFound(why)
            | crate::tags::lookup::Refused::Conflict(why)
            | crate::tags::lookup::Refused::Failed(why) => why,
        })?;
    if named.name.chars().count() > NAME_MOST {
        return Err(format!("name: it is longer than {NAME_MOST} characters"));
    }
    Ok(named)
}

/// `given` as it is kept, by `catalog`.
///
/// # Errors
///
/// Tells what of `given` will not do.
pub fn checked(catalog: &Catalog, given: &Given) -> std::result::Result<Checked, String> {
    let named = named(&given.name, given.reading.as_deref())?;
    let (model, tool) = match (&given.model, given.tool) {
        (Some(_), Some(_)) | (None, None) => {
            return Err(
                "model: a template is of a model that edits pictures, or of a tool, and not of both"
                    .to_owned(),
            );
        }
        (Some(model), None) => (Some(model.clone()), None),
        (None, Some(tool)) => (None, Some(tool)),
    };
    if let Some(id) = &model {
        let found = catalog
            .model(id)
            .ok_or_else(|| format!("model: there is no model `{id}` in the catalogs"))?;
        if !found.family.edits() {
            return Err(format!(
                "model: `{id}` draws gachas, and edits no picture a template is applied to"
            ));
        }
        if given.prompt.trim().is_empty() {
            return Err("prompt: the instruction is empty".to_owned());
        }
        crate::prompt::checked("prompt", &given.prompt)?;
        let most = most_pictures(found.family) - 1;
        if given.references.len() > most {
            return Err(format!(
                "references: a model of {} takes {} pictures, the one a template is applied to \
                 and {most} more at most",
                crate::loras::store::word(found.family),
                most + 1
            ));
        }
        if let Some(twice) = given
            .references
            .iter()
            .enumerate()
            .find_map(|(at, id)| given.references[..at].contains(id).then_some(id))
        {
            return Err(format!("references: picture {twice} is given twice"));
        }
        let count = given.count.unwrap_or(1);
        if !(1..=EDIT_COUNT_MAX).contains(&count) {
            return Err(format!("count: {count} is not from 1 to {EDIT_COUNT_MAX}"));
        }
        return Ok(Checked {
            name: named.name,
            folded: named.folded,
            reading: named.reading,
            model,
            prompt: given.prompt.trim().to_owned(),
            references: given.references.clone(),
            count,
            tool: None,
            tool_id: None,
            edit_options: EditOptions::normalized(found.family, given.magic_prompt, given.snapback),
        });
    }
    let operation = tool.unwrap_or(Operation::Upscale);
    if let Some(id) = &given.tool_id {
        let found = catalog
            .tool(id)
            .ok_or_else(|| format!("tool_id: there is no tool `{id}` in the catalogs"))?;
        if found.kind.operation() != operation {
            return Err(format!(
                "tool_id: `{id}` does the {}, not the {}",
                crate::orders::operation_word(found.kind.operation()),
                crate::orders::operation_word(operation)
            ));
        }
    }
    if !given.prompt.trim().is_empty() || !given.references.is_empty() {
        return Err("prompt: a tool takes no instruction and no references".to_owned());
    }
    if given.count.is_some_and(|count| count != 1) {
        return Err("count: a tool makes one picture".to_owned());
    }
    Ok(Checked {
        name: named.name,
        folded: named.folded,
        reading: named.reading,
        model: None,
        prompt: String::new(),
        references: Vec::new(),
        count: 1,
        tool,
        tool_id: given.tool_id.clone(),
        edit_options: EditOptions::default(),
    })
}

/// The columns of a template, as [`template`] reads them.
const COLUMNS: &str = "id, name, reading, model, prompt, count, tool, tool_id, edit_options, \
     created, updated, \
     (SELECT json_group_array(picture) FROM (SELECT picture FROM template_references \
      WHERE template_id = templates.id ORDER BY position)) AS refs";

fn template(row: &Row) -> rusqlite::Result<Template> {
    let refs: String = row.get("refs")?;
    let tool: Option<String> = row.get("tool")?;
    let edit_options: EditOptions = match row.get::<_, Option<String>>("edit_options")? {
        Some(raw) => serde_json::from_str(&raw).unwrap_or_default(),
        None => EditOptions::default(),
    };
    let operation = |word: &str| match word {
        "cutout" => Operation::Cutout,
        _ => Operation::Upscale,
    };
    Ok(Template {
        id: row.get("id")?,
        name: row.get("name")?,
        reading: row.get("reading")?,
        model: row.get("model")?,
        prompt: row.get("prompt")?,
        references: serde_json::from_str(&refs).unwrap_or_default(),
        count: row.get("count")?,
        tool: tool.as_deref().map(operation),
        tool_id: row.get("tool_id")?,
        edit_options,
        created: row.get("created")?,
        updated: row.get("updated")?,
    })
}

/// The templates, the last changed first.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn list(conn: &Connection) -> Result<Vec<Template>> {
    let templates = conn
        .prepare(&format!(
            "SELECT {COLUMNS} FROM templates ORDER BY updated DESC, id DESC"
        ))?
        .query_map([], template)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(templates)
}

/// Template `id`, if it is there.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn get(conn: &Connection, id: i64) -> Result<Option<Template>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM templates WHERE id = ?1"),
            [id],
            template,
        )
        .optional()?)
}

/// Refuses `pictures` unless each is a finished picture of the shelf that is drawn.
fn drawn(conn: &Connection, pictures: &[i64]) -> Result<()> {
    for id in pictures {
        match crate::store::kind(conn, *id)? {
            Some((Kind::Final, State::Done)) => {}
            Some((Kind::Final, _)) => {
                return Err(Refused::Conflict(format!(
                    "references: picture {id} is not drawn"
                )));
            }
            _ => {
                return Err(Refused::NotFound(format!(
                    "references: there is no finished picture {id}"
                )));
            }
        }
    }
    Ok(())
}

/// Keeps `checked` as template `id` (a new one when there is none), at `now`.
///
/// # Errors
///
/// [`Refused::Conflict`] when another template has the name or a reference is not drawn,
/// [`Refused::NotFound`] when there is no such template or reference, and
/// [`Refused::Failed`] when the database fails.
pub fn keep(conn: &Connection, id: Option<i64>, checked: &Checked, now: i64) -> Result<Template> {
    let other: Option<i64> = conn
        .query_row(
            "SELECT id FROM templates WHERE folded = ?1",
            [&checked.folded],
            |row| row.get(0),
        )
        .optional()?;
    if other.is_some_and(|other| Some(other) != id) {
        return Err(Refused::Conflict(format!(
            "name: another template is named {}",
            checked.name
        )));
    }
    drawn(conn, &checked.references)?;
    let tool = checked.tool.map(crate::orders::operation_word);
    let edit_options = (!checked.edit_options.is_empty())
        .then(|| serde_json::to_string(&checked.edit_options).unwrap_or_default());
    let tx = conn.unchecked_transaction()?;
    let id = if let Some(id) = id {
        let changed = tx.execute(
            "UPDATE templates SET name = ?2, folded = ?3, reading = ?4, model = ?5, prompt = ?6, \
             count = ?7, tool = ?8, tool_id = ?9, edit_options = ?10, updated = ?11 WHERE id = ?1",
            params![
                id,
                checked.name,
                checked.folded,
                checked.reading,
                checked.model,
                checked.prompt,
                checked.count,
                tool,
                checked.tool_id,
                edit_options,
                now
            ],
        )?;
        if changed == 0 {
            return Err(Refused::NotFound(format!("there is no template {id}")));
        }
        tx.execute(
            "DELETE FROM template_references WHERE template_id = ?1",
            [id],
        )?;
        id
    } else {
        tx.execute(
            "INSERT INTO templates (name, folded, reading, model, prompt, count, tool, tool_id, \
             edit_options, created, updated) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
            params![
                checked.name,
                checked.folded,
                checked.reading,
                checked.model,
                checked.prompt,
                checked.count,
                tool,
                checked.tool_id,
                edit_options,
                now
            ],
        )?;
        tx.last_insert_rowid()
    };
    {
        let mut add = tx.prepare(
            "INSERT INTO template_references (template_id, position, picture) VALUES (?1, ?2, ?3)",
        )?;
        for (position, picture) in checked.references.iter().enumerate() {
            add.execute(params![
                id,
                i64::try_from(position).unwrap_or(i64::MAX),
                picture
            ])?;
        }
    }
    tx.commit()?;
    get(conn, id)?.ok_or_else(|| Refused::Failed(format!("template {id} is gone")))
}

/// Deletes template `id`.
///
/// # Errors
///
/// [`Refused::NotFound`] when there is none, [`Refused::Conflict`] while a flow takes it, and
/// [`Refused::Failed`] when the database fails.
pub fn delete(conn: &Connection, id: i64) -> Result<()> {
    let flows: Vec<String> = conn
        .prepare(
            "SELECT DISTINCT f.name FROM flow_steps s JOIN flows f ON f.id = s.flow_id \
             WHERE s.template_id = ?1 ORDER BY f.name",
        )?
        .query_map([id], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    if !flows.is_empty() {
        return Err(Refused::Conflict(format!(
            "template {id} is a step of the flows {}",
            flows.join(", ")
        )));
    }
    if conn.execute("DELETE FROM templates WHERE id = ?1", [id])? == 0 {
        return Err(Refused::NotFound(format!("there is no template {id}")));
    }
    Ok(())
}

/// The names of the templates that take finished picture `picture`.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn holders(conn: &Connection, picture: i64) -> Result<Vec<String>> {
    let names = conn
        .prepare_cached(
            "SELECT DISTINCT t.name FROM template_references r \
             JOIN templates t ON t.id = r.template_id WHERE r.picture = ?1 ORDER BY t.name",
        )?
        .query_map([picture], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    const SUM: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn catalog() -> Catalog {
        image_desk_catalog::parse(&format!(
            "\
files:
  diffusion_models/one.safetensors: {{url: https://example.com/one, sha256: {SUM}, size: 1, role: model}}
  text_encoders/te.safetensors: {{url: https://example.com/te, sha256: {SUM}, size: 1, role: text_encoder}}
  vae/vae.safetensors: {{url: https://example.com/vae, sha256: {SUM}, size: 1, role: vae}}
  ben3/ben3.pth: {{url: https://example.com/ben3, sha256: {SUM}, size: 1, role: model}}
tools:
  - id: ben3
    kind: ben3
    name: BEN3
    files: [{{path: ben3/ben3.pth}}]
models:
  - id: one
    family: anima
    name: One
    files: [{{path: diffusion_models/one.safetensors}}, {{path: text_encoders/te.safetensors}}, {{path: vae/vae.safetensors}}]
    recommended: {{width: 1024, height: 1024, steps: 10, cfg: 1, sampler: euler, scheduler: simple}}
    gacha: {{cut: 0.4}}
  - id: editor
    family: p-h3-image
    name: Editor
    files: [{{path: diffusion_models/one.safetensors}}, {{path: text_encoders/te.safetensors}}, {{path: vae/vae.safetensors}}]
    sigmas: [1.0, 0.5, 0]
    recommended: {{width: 2048, height: 2048, steps: 2, cfg: 1, sampler: euler, scheduler: simple}}
"
        ))
        .unwrap()
    }

    fn edit(name: &str) -> Given {
        Given {
            name: name.into(),
            reading: None,
            model: Some("editor".into()),
            prompt: "make <Picture 1> a night scene".into(),
            references: Vec::new(),
            count: None,
            tool: None,
            tool_id: None,
            magic_prompt: None,
            snapback: None,
        }
    }

    fn tool(name: &str, operation: Operation) -> Given {
        Given {
            model: None,
            prompt: String::new(),
            tool: Some(operation),
            ..edit(name)
        }
    }

    #[test]
    fn a_template_is_of_a_model_that_edits_and_its_instruction_or_of_a_tool() {
        let made = checked(
            &catalog(),
            &Given {
                reading: Some("よる".into()),
                references: vec![3, 4],
                count: Some(2),
                ..edit("  night   scene ")
            },
        )
        .unwrap();
        assert_eq!(
            (made.name.as_str(), made.reading.as_deref()),
            ("night scene", Some("よる"))
        );
        assert_eq!(
            (
                made.model.as_deref(),
                made.references.as_slice(),
                made.count
            ),
            (Some("editor"), &[3, 4][..], 2)
        );
        assert_eq!(
            checked(&catalog(), &edit("a")).unwrap().count,
            1,
            "one when not told"
        );
        let cut = checked(
            &catalog(),
            &Given {
                tool_id: Some("ben3".into()),
                ..tool("cut", Operation::Cutout)
            },
        )
        .unwrap();
        assert_eq!(
            (cut.tool, cut.tool_id.as_deref(), cut.count),
            (Some(Operation::Cutout), Some("ben3"), 1)
        );
    }

    /// Asserts that `given` is refused, telling `told`.
    fn refused(given: &Given, told: &str) {
        let error = checked(&catalog(), given).unwrap_err();
        assert!(error.contains(told), "{error} does not tell {told}");
    }

    #[test]
    fn a_template_of_a_model_that_will_not_do_is_refused_with_why() {
        refused(&edit(" "), "name");
        refused(&edit(&"x".repeat(NAME_MOST + 1)), "name");
        let mut changed = edit("a");
        changed.model = None;
        refused(&changed, "model");
        changed = edit("a");
        changed.tool = Some(Operation::Upscale);
        refused(&changed, "model");
        for (model, told) in [("gone", "gone"), ("one", "gachas")] {
            changed = edit("a");
            changed.model = Some(model.into());
            refused(&changed, told);
        }
        changed = edit("a");
        changed.prompt = " ".into();
        refused(&changed, "prompt");
        for (references, told) in [((1..=8).collect(), "references"), (vec![2, 2], "twice")] {
            changed = edit("a");
            changed.references = references;
            refused(&changed, told);
        }
        for count in [0, EDIT_COUNT_MAX + 1] {
            changed = edit("a");
            changed.count = Some(count);
            refused(&changed, "count");
        }
        changed = edit("a");
        changed.references = (1..=7).collect();
        assert!(checked(&catalog(), &changed).is_ok(), "as many as it takes");
    }

    #[test]
    fn a_template_of_a_tool_that_will_not_do_is_refused_with_why() {
        let mut changed = tool("a", Operation::Upscale);
        changed.prompt = "larger".into();
        refused(&changed, "no instruction");
        changed = tool("a", Operation::Upscale);
        changed.references = vec![1];
        refused(&changed, "references");
        changed = tool("a", Operation::Upscale);
        changed.count = Some(2);
        refused(&changed, "one picture");
        changed = tool("a", Operation::Upscale);
        changed.tool_id = Some("ben3".into());
        refused(&changed, "cutout");
        changed = tool("a", Operation::Cutout);
        changed.tool_id = Some("gone".into());
        refused(&changed, "gone");
    }

    /// A finished picture brought, and so drawn.
    fn picture(conn: &mut Connection) -> i64 {
        crate::store::import(conn, "sea.png", (64, 48), 1).unwrap()
    }

    #[test]
    fn a_template_is_kept_changed_and_deleted_and_holds_its_references() {
        let mut conn = db::memory();
        let (first, second) = (picture(&mut conn), picture(&mut conn));
        let given = Given {
            references: vec![first, second],
            ..edit("night")
        };
        let kept = keep(&conn, None, &checked(&catalog(), &given).unwrap(), 10).unwrap();
        assert_eq!(kept.references, [first, second]);
        assert_eq!((kept.created, kept.updated), (10, 10));
        assert_eq!(holders(&conn, first).unwrap(), ["night"]);
        // another of the same name, as names are told apart
        let clash = keep(
            &conn,
            None,
            &checked(&catalog(), &edit("NIGHT")).unwrap(),
            11,
        );
        assert!(matches!(clash, Err(Refused::Conflict(why)) if why.contains("NIGHT")));
        let cut = keep(
            &conn,
            None,
            &checked(&catalog(), &tool("cut", Operation::Cutout)).unwrap(),
            12,
        )
        .unwrap();
        let names: Vec<String> = list(&conn).unwrap().into_iter().map(|t| t.name).collect();
        assert_eq!(names, ["cut", "night"], "the last changed first");
        // changed: its references take the place of those before
        let changed = Given {
            references: vec![second],
            ..edit("night")
        };
        let changed = keep(
            &conn,
            Some(kept.id),
            &checked(&catalog(), &changed).unwrap(),
            20,
        )
        .unwrap();
        assert_eq!(
            (
                changed.references.as_slice(),
                changed.created,
                changed.updated
            ),
            (&[second][..], 10, 20)
        );
        assert!(holders(&conn, first).unwrap().is_empty());
        let gone = keep(
            &conn,
            Some(999),
            &checked(&catalog(), &edit("x")).unwrap(),
            21,
        );
        assert!(matches!(gone, Err(Refused::NotFound(_))));
        // a reference that is no picture of the shelf
        let none = Given {
            references: vec![999],
            ..edit("other")
        };
        assert!(matches!(
            keep(&conn, None, &checked(&catalog(), &none).unwrap(), 22),
            Err(Refused::NotFound(_))
        ));
        delete(&conn, cut.id).unwrap();
        assert!(get(&conn, cut.id).unwrap().is_none());
        assert!(matches!(delete(&conn, cut.id), Err(Refused::NotFound(_))));
    }
}
