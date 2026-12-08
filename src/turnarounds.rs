//! 360-degree turnaround generation (MiniMini-H3 + 360-degree LoRA) and serial VGGT
//! multiview camera/depth/pointcloud estimation: DB CRUD, state transitions, and uniform frame
//! selection.
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use crate::store::Refused;

/// Minimum and maximum number of turnaround frames extracted per job.
pub const FRAME_COUNT_MIN: u32 = 8;
pub const FRAME_COUNT_MAX: u32 = 16;
pub const FRAME_COUNT_DEFAULT: u32 = 12;

/// A 360-degree turnaround job and its optional serial VGGT geometry estimation state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turnaround {
    pub id: i64,
    pub source_picture: i64,
    pub state: String,
    pub video_file: Option<String>,
    pub frames: Vec<String>,
    pub frame_count: u32,
    pub cutout: bool,
    pub run_vggt: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<u64>,
    pub vggt_state: String,
    pub vggt_cameras_file: Option<String>,
    pub vggt_pointcloud_file: Option<String>,
    pub error: Option<String>,
    pub created: i64,
    pub updated: i64,
}

/// Selects up to `count` uniformly spaced frame indices from `0..total`.
#[must_use]
pub fn select_frame_indices(total: usize, count: usize) -> Vec<usize> {
    if total == 0 || count == 0 {
        return Vec::new();
    }
    if total <= count {
        return (0..total).collect();
    }
    if count == 1 {
        return vec![0];
    }
    (0..count)
        .map(|i| (i * (total - 1)) / (count - 1))
        .collect()
}

fn read_turnaround(row: &Row) -> rusqlite::Result<Turnaround> {
    let frames_raw: String = row.get("frames_json")?;
    let frames: Vec<String> = serde_json::from_str(&frames_raw).unwrap_or_default();
    let frame_count: i64 = row.get("frame_count")?;
    let cutout: i64 = row.get("cutout")?;
    let run_vggt: i64 = row.get("run_vggt")?;
    let seed: Option<i64> = row.get("seed")?;
    Ok(Turnaround {
        id: row.get("id")?,
        source_picture: row.get("source_picture")?,
        state: row.get("state")?,
        video_file: row.get("video_file")?,
        frames,
        frame_count: u32::try_from(frame_count).unwrap_or(FRAME_COUNT_DEFAULT),
        cutout: cutout != 0,
        run_vggt: run_vggt != 0,
        seed: seed.map(i64::cast_unsigned),
        vggt_state: row.get("vggt_state")?,
        vggt_cameras_file: row.get("vggt_cameras_file")?,
        vggt_pointcloud_file: row.get("vggt_pointcloud_file")?,
        error: row.get("error")?,
        created: row.get("created")?,
        updated: row.get("updated")?,
    })
}

const SELECT_COLS: &str = "id, source_picture, state, video_file, frames_json, frame_count, \
    cutout, run_vggt, seed, vggt_state, vggt_cameras_file, vggt_pointcloud_file, error, created, updated";

/// Lists all turnarounds, newest first.
///
/// # Errors
///
/// [`Refused::Failed`] on database error.
pub fn list(conn: &Connection) -> Result<Vec<Turnaround>, Refused> {
    let mut stmt = conn.prepare(&format!(
        "SELECT {SELECT_COLS} FROM turnarounds ORDER BY created DESC, id DESC"
    ))?;
    let rows = stmt
        .query_map([], read_turnaround)?
        .collect::<rusqlite::Result<_>>()?;
    Ok(rows)
}

/// Fetches a turnaround by `id`.
///
/// # Errors
///
/// [`Refused::Failed`] on database error.
pub fn get(conn: &Connection, id: i64) -> Result<Option<Turnaround>, Refused> {
    Ok(conn
        .query_row(
            &format!("SELECT {SELECT_COLS} FROM turnarounds WHERE id = ?1"),
            [id],
            read_turnaround,
        )
        .optional()?)
}

/// Creates a new waiting turnaround job.
///
/// # Errors
///
/// [`Refused::Failed`] on database error.
pub fn create(
    conn: &Connection,
    source_picture: i64,
    frame_count: u32,
    cutout: bool,
    run_vggt: bool,
    now: i64,
) -> Result<Turnaround, Refused> {
    create_with_seed(
        conn,
        source_picture,
        frame_count,
        cutout,
        run_vggt,
        None,
        now,
    )
}

/// Creates a new waiting turnaround job with an optional noise `seed`.
///
/// # Errors
///
/// [`Refused::Failed`] on database error.
pub fn create_with_seed(
    conn: &Connection,
    source_picture: i64,
    frame_count: u32,
    cutout: bool,
    run_vggt: bool,
    seed: Option<u64>,
    now: i64,
) -> Result<Turnaround, Refused> {
    conn.execute(
        "INSERT INTO turnarounds (source_picture, state, frames_json, frame_count, cutout, \
         run_vggt, seed, vggt_state, created, updated) \
         VALUES (?1, 'waiting', '[]', ?2, ?3, ?4, ?5, 'idle', ?6, ?6)",
        params![
            source_picture,
            i64::from(frame_count),
            i64::from(cutout),
            i64::from(run_vggt),
            seed.map(u64::cast_signed),
            now,
        ],
    )?;
    let id = conn.last_insert_rowid();
    get(conn, id)?.ok_or_else(|| Refused::Failed("created turnaround disappeared".into()))
}

/// Deletes a turnaround record.
///
/// # Errors
///
/// [`Refused::NotFound`] when it does not exist, or [`Refused::Failed`].
pub fn delete(conn: &Connection, id: i64) -> Result<(), Refused> {
    let removed = conn.execute("DELETE FROM turnarounds WHERE id = ?1", [id])?;
    if removed == 0 {
        return Err(Refused::NotFound(format!("there is no turnaround {id}")));
    }
    Ok(())
}

/// Cancels a waiting or running turnaround (and any waiting/running VGGT step).
///
/// # Errors
///
/// [`Refused::NotFound`] when it does not exist, or [`Refused::Failed`].
pub fn cancel(conn: &Connection, id: i64, now: i64) -> Result<Turnaround, Refused> {
    let Some(current) = get(conn, id)? else {
        return Err(Refused::NotFound(format!("there is no turnaround {id}")));
    };
    let next_state = if matches!(current.state.as_str(), "waiting" | "running") {
        "cancelled"
    } else {
        current.state.as_str()
    };
    let next_vggt = if matches!(current.vggt_state.as_str(), "waiting" | "running") {
        "cancelled"
    } else {
        current.vggt_state.as_str()
    };
    conn.execute(
        "UPDATE turnarounds SET state = ?1, vggt_state = ?2, updated = ?3 WHERE id = ?4",
        params![next_state, next_vggt, now, id],
    )?;
    get(conn, id)?.ok_or_else(|| Refused::Failed("cancelled turnaround disappeared".into()))
}

/// Claims the next turnaround needing Step 1 (MiniMini-H3 360 generation).
///
/// # Errors
///
/// [`Refused::Failed`] on database error.
pub fn claim_next_step1(conn: &Connection, now: i64) -> Result<Option<Turnaround>, Refused> {
    let next = conn
        .query_row(
            &format!(
                "SELECT {SELECT_COLS} FROM turnarounds WHERE state IN ('running', 'waiting') \
                 ORDER BY CASE state WHEN 'running' THEN 0 ELSE 1 END, id ASC LIMIT 1"
            ),
            [],
            read_turnaround,
        )
        .optional()?;
    let Some(mut item) = next else {
        return Ok(None);
    };
    if item.state == "waiting" {
        conn.execute(
            "UPDATE turnarounds SET state = 'running', updated = ?1 WHERE id = ?2",
            params![now, item.id],
        )?;
        "running".clone_into(&mut item.state);
        item.updated = now;
    }
    Ok(Some(item))
}

/// Completes Step 1 for turnaround `id`. If `run_vggt` is enabled, automatically transitions
/// `vggt_state` to `'waiting'` for serial Step 2 execution.
///
/// # Errors
///
/// [`Refused::NotFound`] or [`Refused::Failed`].
pub fn finish_step1(
    conn: &Connection,
    id: i64,
    video_file: Option<&str>,
    frames: &[String],
    now: i64,
) -> Result<Turnaround, Refused> {
    let Some(current) = get(conn, id)? else {
        return Err(Refused::NotFound(format!("there is no turnaround {id}")));
    };
    let frames_json = serde_json::to_string(frames).map_err(|e| Refused::Failed(e.to_string()))?;
    let vggt_state = if current.run_vggt && !frames.is_empty() {
        "waiting"
    } else {
        "idle"
    };
    conn.execute(
        "UPDATE turnarounds SET state = 'done', video_file = ?1, frames_json = ?2, \
         vggt_state = ?3, error = NULL, updated = ?4 WHERE id = ?5",
        params![video_file, frames_json, vggt_state, now, id],
    )?;
    get(conn, id)?.ok_or_else(|| Refused::Failed("updated turnaround disappeared".into()))
}

/// Marks Step 1 as failed.
///
/// # Errors
///
/// [`Refused::Failed`] on database error.
pub fn fail_step1(conn: &Connection, id: i64, error: &str, now: i64) -> Result<(), Refused> {
    conn.execute(
        "UPDATE turnarounds SET state = 'failed', error = ?1, updated = ?2 WHERE id = ?3",
        params![error, now, id],
    )?;
    Ok(())
}

/// Enqueues Step 2 (VGGT estimation) for a completed turnaround with extracted frames.
///
/// # Errors
///
/// [`Refused::NotFound`], [`Refused::Conflict`] when Step 1 is not done or frames are empty, or
/// [`Refused::Failed`].
pub fn queue_vggt(conn: &Connection, id: i64, now: i64) -> Result<Turnaround, Refused> {
    let Some(current) = get(conn, id)? else {
        return Err(Refused::NotFound(format!("there is no turnaround {id}")));
    };
    if current.state != "done" || current.frames.is_empty() {
        return Err(Refused::Conflict(
            "turnaround must finish Step 1 with extracted frames before running VGGT".into(),
        ));
    }
    conn.execute(
        "UPDATE turnarounds SET vggt_state = 'waiting', error = NULL, updated = ?1 WHERE id = ?2",
        params![now, id],
    )?;
    get(conn, id)?.ok_or_else(|| Refused::Failed("queued turnaround disappeared".into()))
}

/// Claims the next turnaround needing Step 2 (VGGT estimation).
///
/// # Errors
///
/// [`Refused::Failed`] on database error.
pub fn claim_next_vggt(conn: &Connection, now: i64) -> Result<Option<Turnaround>, Refused> {
    let next = conn
        .query_row(
            &format!(
                "SELECT {SELECT_COLS} FROM turnarounds \
                 WHERE state = 'done' AND vggt_state IN ('running', 'waiting') \
                 ORDER BY CASE vggt_state WHEN 'running' THEN 0 ELSE 1 END, id ASC LIMIT 1"
            ),
            [],
            read_turnaround,
        )
        .optional()?;
    let Some(mut item) = next else {
        return Ok(None);
    };
    if item.vggt_state == "waiting" {
        conn.execute(
            "UPDATE turnarounds SET vggt_state = 'running', updated = ?1 WHERE id = ?2",
            params![now, item.id],
        )?;
        "running".clone_into(&mut item.vggt_state);
        item.updated = now;
    }
    Ok(Some(item))
}

/// Marks Step 2 (VGGT) as completed with its output artifact relative paths.
///
/// # Errors
///
/// [`Refused::NotFound`] or [`Refused::Failed`].
pub fn finish_vggt(
    conn: &Connection,
    id: i64,
    cameras_file: Option<&str>,
    pointcloud_file: Option<&str>,
    now: i64,
) -> Result<Turnaround, Refused> {
    conn.execute(
        "UPDATE turnarounds SET vggt_state = 'done', vggt_cameras_file = ?1, \
         vggt_pointcloud_file = ?2, error = NULL, updated = ?3 WHERE id = ?4",
        params![cameras_file, pointcloud_file, now, id],
    )?;
    get(conn, id)?.ok_or_else(|| Refused::NotFound(format!("there is no turnaround {id}")))
}

/// Marks Step 2 (VGGT) as failed.
///
/// # Errors
///
/// [`Refused::Failed`] on database error.
pub fn fail_vggt(conn: &Connection, id: i64, error: &str, now: i64) -> Result<(), Refused> {
    conn.execute(
        "UPDATE turnarounds SET vggt_state = 'failed', error = ?1, updated = ?2 WHERE id = ?3",
        params![error, now, id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    #[test]
    fn select_frame_indices_picks_uniformly() {
        assert_eq!(select_frame_indices(0, 12), Vec::<usize>::new());
        assert_eq!(select_frame_indices(5, 12), vec![0, 1, 2, 3, 4]);
        assert_eq!(select_frame_indices(25, 5), vec![0, 6, 12, 18, 24]);
        assert_eq!(select_frame_indices(10, 1), vec![0]);
    }

    #[test]
    fn turnaround_crud_and_serial_vggt_transition() {
        let conn = db::memory();
        let created = create(&conn, 42, 12, true, true, 100).expect("create");
        assert_eq!(created.source_picture, 42);
        assert_eq!(created.state, "waiting");
        assert_eq!(created.vggt_state, "idle");
        assert!(created.cutout);
        assert!(created.run_vggt);

        let claimed = claim_next_step1(&conn, 110).expect("claim1").unwrap();
        assert_eq!(claimed.id, created.id);
        assert_eq!(claimed.state, "running");

        let frames = vec!["frames/000.png".to_owned(), "frames/001.png".to_owned()];
        let after1 =
            finish_step1(&conn, created.id, Some("turnaround.mp4"), &frames, 120).expect("finish1");
        assert_eq!(after1.state, "done");
        assert_eq!(after1.vggt_state, "waiting");
        assert_eq!(after1.frames, frames);

        let claimed2 = claim_next_vggt(&conn, 130).expect("claim2").unwrap();
        assert_eq!(claimed2.id, created.id);
        assert_eq!(claimed2.vggt_state, "running");

        let after2 = finish_vggt(
            &conn,
            created.id,
            Some("vggt/cameras.json"),
            Some("vggt/pointcloud.ply"),
            140,
        )
        .expect("finish2");
        assert_eq!(after2.vggt_state, "done");
        assert_eq!(
            after2.vggt_cameras_file.as_deref(),
            Some("vggt/cameras.json")
        );

        // Manual re-run of VGGT
        let requeued = queue_vggt(&conn, created.id, 150).expect("requeue");
        assert_eq!(requeued.vggt_state, "waiting");

        // Cancel transitions waiting VGGT to cancelled
        let cancelled = cancel(&conn, created.id, 160).expect("cancel");
        assert_eq!(cancelled.state, "done");
        assert_eq!(cancelled.vggt_state, "cancelled");

        delete(&conn, created.id).expect("delete");
        assert!(get(&conn, created.id).expect("get").is_none());
    }
}
