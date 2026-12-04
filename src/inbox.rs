//! The inbox: pictures another tool hands the desk to have something done with them, each with
//! who sent it, what they ask, and where it came from, as they told it. The desk keeps what it
//! is told as it is, knowing nothing of who sends. A picture waits in the inbox, not on the
//! shelf, until the user takes it (it is brought onto the shelf, into the album too if the user
//! asks) or throws it away. Its PNG and its small picture are kept in the folder `inbox` of the
//! state directory, named by its id as those of the shelf are.
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::store::Refused;

type Result<T> = std::result::Result<T, Refused>;

/// The most pictures the inbox holds: one more is refused until some are taken or thrown away.
pub const MOST: usize = 100;
/// The longest name of who sends, in characters.
pub const SENDER_MOST: usize = 40;
/// The longest note of what is asked, and the longest hint of where a picture came from and
/// name of its file, in characters.
pub const NOTE_MOST: usize = 500;
pub const SOURCE_MOST: usize = 200;

/// What comes with a picture handed in, as the sender tells it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Given {
    /// Who sends it.
    pub sender: String,
    /// What they ask to be done with it.
    pub note: String,
    /// Where it came from, in a few words.
    #[serde(default)]
    pub source: Option<String>,
    /// The name of its file.
    #[serde(default)]
    pub name: Option<String>,
}

/// A picture of the inbox, as it is told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Item {
    pub id: i64,
    pub sender: String,
    pub note: String,
    pub source: Option<String>,
    pub name: Option<String>,
    pub width: u32,
    pub height: u32,
    /// When it came: Unix time in milliseconds.
    pub received: i64,
    /// Where it is fetched whole, and small.
    pub picture: String,
    pub small: String,
}

/// `text` as it is kept: on one line, without the space around it; `None` when nothing is
/// left.
fn line(text: &str) -> Option<String> {
    let line = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!line.is_empty()).then_some(line)
}

/// `given` as it is kept: each on one line, the sender and the note told.
///
/// # Errors
///
/// Tells what of `given` will not do.
pub fn checked(given: &Given) -> std::result::Result<Given, String> {
    let sender = line(&given.sender).ok_or("sender: say who sends it")?;
    if sender.chars().count() > SENDER_MOST {
        return Err(format!(
            "sender: it is longer than {SENDER_MOST} characters"
        ));
    }
    let note = line(&given.note).ok_or("note: say what is asked of it")?;
    if note.chars().count() > NOTE_MOST {
        return Err(format!("note: it is longer than {NOTE_MOST} characters"));
    }
    let short =
        |field: &str, text: &Option<String>| -> std::result::Result<Option<String>, String> {
            match text.as_deref().and_then(line) {
                Some(text) if text.chars().count() > SOURCE_MOST => Err(format!(
                    "{field}: it is longer than {SOURCE_MOST} characters"
                )),
                text => Ok(text),
            }
        };
    Ok(Given {
        sender,
        note,
        source: short("source", &given.source)?,
        name: short("name", &given.name)?,
    })
}

const COLUMNS: &str = "id, sender, note, source, name, width, height, received";

fn item(row: &Row) -> rusqlite::Result<Item> {
    let id: i64 = row.get("id")?;
    Ok(Item {
        id,
        sender: row.get("sender")?,
        note: row.get("note")?,
        source: row.get("source")?,
        name: row.get("name")?,
        width: row.get("width")?,
        height: row.get("height")?,
        received: row.get("received")?,
        picture: format!("/api/inbox/{id}/picture"),
        small: format!("/api/inbox/{id}/small"),
    })
}

/// How many pictures the inbox holds.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn count(conn: &Connection) -> Result<usize> {
    let count: i64 = conn.query_row("SELECT count(*) FROM inbox", [], |row| row.get(0))?;
    Ok(usize::try_from(count).unwrap_or(usize::MAX))
}

/// Keeps a picture of `size` handed in with `given` (as [`checked`] tells it) at `now`, and
/// answers with its id.
///
/// # Errors
///
/// [`Refused::Conflict`] while the inbox holds [`MOST`] pictures, and [`Refused::Failed`] when
/// the database fails.
pub fn add(conn: &Connection, given: &Given, size: (u32, u32), now: i64) -> Result<i64> {
    if count(conn)? >= MOST {
        return Err(Refused::Conflict(format!(
            "the inbox holds {MOST} pictures, as many as it takes: hand this one in once the \
             user has taken some or thrown them away"
        )));
    }
    conn.execute(
        "INSERT INTO inbox (sender, note, source, name, width, height, received) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            given.sender,
            given.note,
            given.source,
            given.name,
            size.0,
            size.1,
            now
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// The pictures of the inbox, in the order they came.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn list(conn: &Connection) -> Result<Vec<Item>> {
    let items = conn
        .prepare(&format!("SELECT {COLUMNS} FROM inbox ORDER BY id"))?
        .query_map([], item)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(items)
}

/// Picture `id` of the inbox, if it is there.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn get(conn: &Connection, id: i64) -> Result<Option<Item>> {
    Ok(conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM inbox WHERE id = ?1"),
            [id],
            item,
        )
        .optional()?)
}

/// Takes picture `id` out of the inbox.
///
/// # Errors
///
/// [`Refused::NotFound`] when it is not there, and [`Refused::Failed`] when the database fails.
pub fn remove(conn: &Connection, id: i64) -> Result<()> {
    if conn.execute("DELETE FROM inbox WHERE id = ?1", [id])? == 0 {
        return Err(Refused::NotFound(format!(
            "there is no picture {id} in the inbox"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn given(sender: &str, note: &str) -> Given {
        Given {
            sender: sender.into(),
            note: note.into(),
            source: None,
            name: None,
        }
    }

    #[test]
    fn what_comes_with_a_picture_is_kept_on_one_line_and_who_sends_and_what_they_ask_are_told() {
        let kept = checked(&Given {
            source: Some("  shot 3,\n frame 120 ".into()),
            name: Some(" ".into()),
            ..given(" video-desk\t", "夕方の\n光にして")
        })
        .unwrap();
        assert_eq!(
            kept,
            Given {
                sender: "video-desk".into(),
                note: "夕方の 光にして".into(),
                source: Some("shot 3, frame 120".into()),
                name: None,
            }
        );
        for (wrong, told) in [
            (given(" ", "a"), "sender"),
            (given(&"x".repeat(SENDER_MOST + 1), "a"), "sender"),
            (given("a", "\n"), "note"),
            (given("a", &"字".repeat(NOTE_MOST + 1)), "note"),
            (
                Given {
                    source: Some("y".repeat(SOURCE_MOST + 1)),
                    ..given("a", "b")
                },
                "source",
            ),
        ] {
            let error = checked(&wrong).unwrap_err();
            assert!(error.contains(told), "{error} does not tell {told}");
        }
    }

    #[test]
    fn the_inbox_keeps_what_came_in_its_order_up_to_as_many_as_it_takes() {
        let conn = db::memory();
        let first = add(&conn, &given("video-desk", "make it evening"), (64, 48), 10).unwrap();
        let second = add(&conn, &given("renderer", "cut it out"), (32, 32), 11).unwrap();
        let items = list(&conn).unwrap();
        let ids: Vec<i64> = items.iter().map(|item| item.id).collect();
        assert_eq!(ids, [first, second], "in the order they came");
        assert_eq!(
            (items[0].width, items[0].received, items[0].small.as_str()),
            (64, 10, format!("/api/inbox/{first}/small").as_str())
        );
        remove(&conn, first).unwrap();
        assert!(get(&conn, first).unwrap().is_none());
        assert!(matches!(remove(&conn, first), Err(Refused::NotFound(_))));
        for at in 1..MOST {
            add(&conn, &given("a", "b"), (8, 8), i64::try_from(at).unwrap()).unwrap();
        }
        assert_eq!(count(&conn).unwrap(), MOST);
        assert!(matches!(
            add(&conn, &given("a", "b"), (8, 8), 999),
            Err(Refused::Conflict(why)) if why.contains("100")
        ));
    }
}
