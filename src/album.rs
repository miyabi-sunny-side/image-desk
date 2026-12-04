//! The album: the finished pictures of the shelf the user keeps (of gachas, of edits, brought),
//! each a mark on a picture, not a copy of it, and the labels the user puts on them, any number
//! on one picture. A picture with a label is in the album; one may be in it without any. A
//! picture in the album is not deleted until it is taken out of it; a label let go of leaves
//! its pictures in the album. Another tool chooses pictures by the list of the labels and that
//! of the album, and fetches them as the page does: the desk knows nothing of who asks.
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::queue::{Kind, State};
use crate::store::{self, FinalView, Made, Refused};
use crate::templates;

type Result<T> = std::result::Result<T, Refused>;

/// A label, as it is kept and told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Label {
    pub id: i64,
    pub name: String,
    pub reading: Option<String>,
    /// How many pictures of the album bear it.
    pub count: u64,
    /// When it was made and changed last: Unix time in milliseconds.
    pub created: i64,
    pub updated: i64,
}

/// A label as the user gives it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Given {
    pub name: String,
    #[serde(default)]
    pub reading: Option<String>,
}

/// A label on a picture: its id and its name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Tag {
    pub id: i64,
    pub name: String,
}

/// A picture of the album: the finished picture as the shelf tells it, since when it is in the
/// album, its labels, and where it is fetched whole and small.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Entry {
    #[serde(flatten)]
    pub made: FinalView,
    /// When it was put in the album: Unix time in milliseconds.
    pub added: i64,
    pub labels: Vec<Tag>,
    pub picture: String,
    pub small: String,
}

/// A page of the album and how many pictures there are in all of what was asked for.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Page {
    pub pictures: Vec<Entry>,
    pub total: u64,
    pub offset: u32,
    pub limit: u32,
}

/// The labels, by their names, each with how many pictures bear it.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn labels(conn: &Connection) -> Result<Vec<Label>> {
    let labels = conn
        .prepare(
            "SELECT id, name, reading, created, updated, \
             (SELECT count(*) FROM album_labels WHERE label_id = labels.id) AS count \
             FROM labels ORDER BY folded, id",
        )?
        .query_map([], |row| {
            Ok(Label {
                id: row.get("id")?,
                name: row.get("name")?,
                reading: row.get("reading")?,
                count: row.get::<_, i64>("count")?.cast_unsigned(),
                created: row.get("created")?,
                updated: row.get("updated")?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(labels)
}

/// How many pictures are in the album.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn size(conn: &Connection) -> Result<u64> {
    let count: i64 = conn.query_row("SELECT count(*) FROM album", [], |row| row.get(0))?;
    Ok(count.cast_unsigned())
}

fn label(conn: &Connection, id: i64) -> Result<Option<Label>> {
    Ok(labels(conn)?.into_iter().find(|label| label.id == id))
}

/// Keeps `given` as label `id` (a new one when there is none), at `now`.
///
/// # Errors
///
/// [`Refused::Conflict`] when another label has the name, [`Refused::NotFound`] when there is
/// no such label, and [`Refused::Failed`] when the database fails. Whether the name will do is
/// told by [`named`], before.
pub fn keep(
    conn: &Connection,
    id: Option<i64>,
    named: &crate::tags::sets::Named,
    now: i64,
) -> Result<Label> {
    let other: Option<i64> = conn
        .query_row(
            "SELECT id FROM labels WHERE folded = ?1",
            [&named.folded],
            |row| row.get(0),
        )
        .optional()?;
    if other.is_some_and(|other| Some(other) != id) {
        return Err(Refused::Conflict(format!(
            "name: another label is named {}",
            named.name
        )));
    }
    let id = if let Some(id) = id {
        let changed = conn.execute(
            "UPDATE labels SET name = ?2, folded = ?3, reading = ?4, updated = ?5 WHERE id = ?1",
            params![id, named.name, named.folded, named.reading, now],
        )?;
        if changed == 0 {
            return Err(Refused::NotFound(format!("there is no label {id}")));
        }
        id
    } else {
        conn.execute(
            "INSERT INTO labels (name, folded, reading, created, updated) \
             VALUES (?1, ?2, ?3, ?4, ?4)",
            params![named.name, named.folded, named.reading, now],
        )?;
        conn.last_insert_rowid()
    };
    label(conn, id)?.ok_or_else(|| Refused::Failed(format!("label {id} is gone")))
}

/// `given` named as a label keeps it.
///
/// # Errors
///
/// Tells why the name or the reading will not do.
pub fn named(given: &Given) -> std::result::Result<crate::tags::sets::Named, String> {
    templates::named(&given.name, given.reading.as_deref())
}

/// Lets label `id` go. Its pictures stay in the album.
///
/// # Errors
///
/// [`Refused::NotFound`] when there is none, and [`Refused::Failed`] when the database fails.
pub fn delete_label(conn: &Connection, id: i64) -> Result<()> {
    if conn.execute("DELETE FROM labels WHERE id = ?1", [id])? == 0 {
        return Err(Refused::NotFound(format!("there is no label {id}")));
    }
    Ok(())
}

/// Puts finished picture `picture` in the album at `now`, unless it is in it already.
///
/// # Errors
///
/// [`Refused::NotFound`] when it is no finished picture of the shelf, [`Refused::Conflict`]
/// when it is not drawn, and [`Refused::Failed`] when the database fails.
pub fn add(conn: &Connection, picture: i64, now: i64) -> Result<()> {
    match store::kind(conn, picture)? {
        Some((Kind::Final, State::Done)) => {}
        Some((Kind::Final, _)) => {
            return Err(Refused::Conflict(format!(
                "picture {picture} is not drawn, and a picture of the album is"
            )));
        }
        _ => {
            return Err(Refused::NotFound(format!(
                "there is no finished picture {picture}"
            )));
        }
    }
    conn.execute(
        "INSERT INTO album (picture, added) VALUES (?1, ?2) ON CONFLICT (picture) DO NOTHING",
        params![picture, now],
    )?;
    Ok(())
}

/// Takes `picture` out of the album, with its labels.
///
/// # Errors
///
/// [`Refused::NotFound`] when it is not in it, and [`Refused::Failed`] when the database fails.
pub fn remove(conn: &Connection, picture: i64) -> Result<()> {
    if conn.execute("DELETE FROM album WHERE picture = ?1", [picture])? == 0 {
        return Err(Refused::NotFound(format!(
            "picture {picture} is not in the album"
        )));
    }
    Ok(())
}

/// Puts label `label` on `picture`, which is put in the album at `now` when it is not in it.
///
/// # Errors
///
/// As [`add`], and [`Refused::NotFound`] when there is no such label.
pub fn put_label(conn: &Connection, picture: i64, label: i64, now: i64) -> Result<()> {
    let known: Option<i64> = conn
        .query_row("SELECT id FROM labels WHERE id = ?1", [label], |row| {
            row.get(0)
        })
        .optional()?;
    if known.is_none() {
        return Err(Refused::NotFound(format!("there is no label {label}")));
    }
    let tx = conn.unchecked_transaction()?;
    add(&tx, picture, now)?;
    tx.execute(
        "INSERT INTO album_labels (picture, label_id) VALUES (?1, ?2) \
         ON CONFLICT (picture, label_id) DO NOTHING",
        params![picture, label],
    )?;
    tx.commit()?;
    Ok(())
}

/// Takes label `label` off `picture`, which stays in the album.
///
/// # Errors
///
/// [`Refused::NotFound`] when the picture is not in the album, and [`Refused::Failed`] when the
/// database fails.
pub fn take_label(conn: &Connection, picture: i64, label: i64) -> Result<()> {
    if !holds(conn, picture)? {
        return Err(Refused::NotFound(format!(
            "picture {picture} is not in the album"
        )));
    }
    conn.execute(
        "DELETE FROM album_labels WHERE picture = ?1 AND label_id = ?2",
        params![picture, label],
    )?;
    Ok(())
}

/// Whether `picture` is in the album.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn holds(conn: &Connection, picture: i64) -> Result<bool> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM album WHERE picture = ?1)",
        [picture],
        |row| row.get(0),
    )?)
}

/// `made`, a finished picture of the album, as the album tells it.
fn entry(conn: &Connection, made: FinalView) -> Result<Entry> {
    let id = made.id;
    let added: i64 = conn.query_row("SELECT added FROM album WHERE picture = ?1", [id], |row| {
        row.get(0)
    })?;
    let labels = conn
        .prepare_cached(
            "SELECT l.id, l.name FROM album_labels a JOIN labels l ON l.id = a.label_id \
             WHERE a.picture = ?1 ORDER BY l.folded, l.id",
        )?
        .query_map([id], |row| {
            Ok(Tag {
                id: row.get(0)?,
                name: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(Entry {
        made,
        added,
        labels,
        picture: format!("/api/finals/{id}/picture"),
        small: format!("/api/finals/{id}/small"),
    })
}

/// `picture` as the album tells it, when it is in it.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn get(conn: &Connection, picture: i64) -> Result<Option<Entry>> {
    if !holds(conn, picture)? {
        return Ok(None);
    }
    match store::final_view(conn, picture)? {
        Some(made) => Ok(Some(entry(conn, made)?)),
        None => Ok(None),
    }
}

/// The pictures of the album that bear every label of `labels` and were made as `kind` tells,
/// the last put in first, from `offset` on, at most `limit`.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn page(
    conn: &Connection,
    labels: &[i64],
    kind: Option<Made>,
    offset: u32,
    limit: u32,
) -> Result<Page> {
    let (made, total) = store::album_finals(conn, labels, kind, offset, limit)?;
    let pictures = made
        .into_iter()
        .map(|made| entry(conn, made))
        .collect::<Result<_>>()?;
    Ok(Page {
        pictures,
        total,
        offset,
        limit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn picture(conn: &mut Connection) -> i64 {
        store::import(conn, "sea.png", (64, 48), 1).unwrap()
    }

    fn label_of(conn: &Connection, name: &str) -> i64 {
        let named = named(&Given {
            name: name.into(),
            reading: None,
        })
        .unwrap();
        keep(conn, None, &named, 5).unwrap().id
    }

    fn ids(page: &Page) -> Vec<i64> {
        page.pictures.iter().map(|entry| entry.made.id).collect()
    }

    #[test]
    fn a_picture_is_put_in_the_album_once_and_taken_out_with_its_labels() {
        let mut conn = db::memory();
        let id = picture(&mut conn);
        assert!(get(&conn, id).unwrap().is_none());
        add(&conn, id, 10).unwrap();
        add(&conn, id, 20).unwrap();
        let entry = get(&conn, id).unwrap().unwrap();
        assert_eq!(
            (entry.added, entry.made.kind),
            (10, Made::Import),
            "since it was first"
        );
        assert_eq!(
            (entry.picture.as_str(), entry.small.as_str()),
            (
                format!("/api/finals/{id}/picture").as_str(),
                format!("/api/finals/{id}/small").as_str()
            )
        );
        let sea = label_of(&conn, "sea");
        put_label(&conn, id, sea, 30).unwrap();
        assert_eq!(labels(&conn).unwrap()[0].count, 1);
        remove(&conn, id).unwrap();
        assert!(!holds(&conn, id).unwrap());
        assert_eq!(
            labels(&conn).unwrap()[0].count,
            0,
            "its labels went with it"
        );
        assert!(matches!(remove(&conn, id), Err(Refused::NotFound(_))));
        assert!(matches!(add(&conn, 999, 1), Err(Refused::NotFound(_))));
    }

    #[test]
    fn a_label_put_on_a_picture_puts_it_in_the_album_and_taken_off_leaves_it_there() {
        let mut conn = db::memory();
        let id = picture(&mut conn);
        let (sea, sky) = (label_of(&conn, "sea"), label_of(&conn, "sky"));
        put_label(&conn, id, sky, 10).unwrap();
        put_label(&conn, id, sea, 11).unwrap();
        put_label(&conn, id, sea, 12).unwrap();
        let entry = get(&conn, id).unwrap().unwrap();
        let names: Vec<&str> = entry.labels.iter().map(|tag| tag.name.as_str()).collect();
        assert_eq!((names, entry.added), (vec!["sea", "sky"], 10));
        take_label(&conn, id, sea).unwrap();
        assert_eq!(get(&conn, id).unwrap().unwrap().labels.len(), 1);
        take_label(&conn, id, sky).unwrap();
        assert!(holds(&conn, id).unwrap(), "in the album without a label");
        assert!(matches!(
            put_label(&conn, id, 999, 1),
            Err(Refused::NotFound(_))
        ));
        let other = picture(&mut conn);
        assert!(matches!(
            take_label(&conn, other, sea),
            Err(Refused::NotFound(_))
        ));
    }

    #[test]
    fn a_label_is_named_once_renamed_and_let_go_of_leaving_its_pictures() {
        let mut conn = db::memory();
        let id = picture(&mut conn);
        let sea = label_of(&conn, "sea");
        put_label(&conn, id, sea, 10).unwrap();
        let clash = named(&Given {
            name: "SEA".into(),
            reading: None,
        })
        .unwrap();
        assert!(matches!(
            keep(&conn, None, &clash, 6),
            Err(Refused::Conflict(_))
        ));
        let renamed = named(&Given {
            name: "ocean".into(),
            reading: Some("うみ".into()),
        })
        .unwrap();
        let kept = keep(&conn, Some(sea), &renamed, 7).unwrap();
        assert_eq!(
            (kept.name.as_str(), kept.reading.as_deref(), kept.count),
            ("ocean", Some("うみ"), 1)
        );
        let free = named(&Given {
            name: "lake".into(),
            reading: None,
        })
        .unwrap();
        assert!(matches!(
            keep(&conn, Some(999), &free, 8),
            Err(Refused::NotFound(_))
        ));
        delete_label(&conn, sea).unwrap();
        assert!(labels(&conn).unwrap().is_empty());
        assert!(holds(&conn, id).unwrap(), "the picture stays");
        assert!(
            named(&Given {
                name: " ".into(),
                reading: None
            })
            .is_err()
        );
    }

    #[test]
    fn the_album_is_told_the_last_put_in_first_of_every_label_asked_for_a_page_at_a_time() {
        let mut conn = db::memory();
        let (sea, sky) = (label_of(&conn, "sea"), label_of(&conn, "sky"));
        let pictures: Vec<i64> = (0..4).map(|_| picture(&mut conn)).collect();
        for (at, id) in pictures.iter().enumerate() {
            add(&conn, *id, 100 + i64::try_from(at).unwrap()).unwrap();
        }
        put_label(&conn, pictures[0], sea, 200).unwrap();
        put_label(&conn, pictures[1], sea, 201).unwrap();
        put_label(&conn, pictures[1], sky, 202).unwrap();
        let all = page(&conn, &[], None, 0, 10).unwrap();
        assert_eq!(
            ids(&all),
            [pictures[3], pictures[2], pictures[1], pictures[0]]
        );
        assert_eq!(all.total, 4);
        assert_eq!(
            ids(&page(&conn, &[sea], None, 0, 10).unwrap()),
            [pictures[1], pictures[0]]
        );
        assert_eq!(
            ids(&page(&conn, &[sea, sky], None, 0, 10).unwrap()),
            [pictures[1]],
            "every label"
        );
        let second = page(&conn, &[], None, 2, 2).unwrap();
        assert_eq!(
            (ids(&second), second.total),
            (vec![pictures[1], pictures[0]], 4)
        );
        assert!(
            page(&conn, &[], Some(Made::Gacha), 0, 10)
                .unwrap()
                .pictures
                .is_empty()
        );
        assert_eq!(
            page(&conn, &[], Some(Made::Import), 0, 10).unwrap().total,
            4
        );
        assert_eq!(size(&conn).unwrap(), 4);
        // a picture of the shelf not in the album is not told
        picture(&mut conn);
        assert_eq!(page(&conn, &[], None, 0, 10).unwrap().total, 4);
    }
}
