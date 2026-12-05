//! 3D poses: CRUD storage, filename-based control map classification, safe ZIP import, and
//! schema validation for `PoseDocument` JSON.
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Cursor, Read as _};
use std::path::Path;

use crate::store::Refused;

/// Maximum length of a pose name, in characters.
pub const NAME_MAX: usize = 200;
/// Maximum total uncompressed size of an imported ZIP archive (64 MiB).
pub const ZIP_UNCOMPRESSED_MAX: u64 = 64 << 20;
/// Maximum number of files inspected in an imported ZIP archive.
pub const ZIP_ENTRIES_MAX: usize = 32;

/// A saved 3D pose (or externally imported pose map set).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    pub id: i64,
    pub name: String,
    pub reading: String,
    pub pose_json: Option<Value>,
    pub tags: String,
    pub openpose_image: Option<i64>,
    pub depth_image: Option<i64>,
    pub normal_image: Option<i64>,
    pub preview_image: Option<i64>,
    pub created: i64,
    pub updated: i64,
}

/// Payload for creating a pose (`POST /api/poses`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreatePose {
    pub name: String,
    #[serde(default)]
    pub reading: String,
    #[serde(default)]
    pub pose_json: Option<Value>,
    #[serde(default)]
    pub tags: String,
    #[serde(default)]
    pub openpose_image: Option<i64>,
    #[serde(default)]
    pub depth_image: Option<i64>,
    #[serde(default)]
    pub normal_image: Option<i64>,
    #[serde(default)]
    pub preview_image: Option<i64>,
}

/// Payload for updating a pose (`PATCH /api/poses/{id}`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdatePose {
    pub name: Option<String>,
    pub reading: Option<String>,
    pub pose_json: Option<Option<Value>>,
    pub tags: Option<String>,
    pub openpose_image: Option<Option<i64>>,
    pub depth_image: Option<Option<i64>>,
    pub normal_image: Option<Option<i64>>,
    pub preview_image: Option<Option<i64>>,
}

/// Which control map slot an imported filename maps to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapSlot {
    Openpose,
    Depth,
    Normal,
    Preview,
}

/// Classifies an imported filename into `Openpose`, `Depth`, `Normal`, or `Preview`.
#[must_use]
pub fn classify_filename(filename: &str) -> MapSlot {
    let base = Path::new(filename)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(filename)
        .to_ascii_lowercase();
    if base.contains("openpose") || base.contains("pose") {
        MapSlot::Openpose
    } else if base.contains("depth") {
        MapSlot::Depth
    } else if base.contains("normal") {
        MapSlot::Normal
    } else {
        MapSlot::Preview
    }
}

/// Folds a pose name for case-insensitive uniqueness checks.
#[must_use]
pub fn fold_name(name: &str) -> String {
    name.split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Validates a pose JSON document (`version: 1`, `camera`, `actors`).
///
/// # Errors
///
/// Explains which required field is missing or invalid.
pub fn validate_pose_json(doc: &Value) -> Result<(), String> {
    let Some(obj) = doc.as_object() else {
        return Err("pose_json: must be a JSON object".into());
    };
    if obj.get("version").and_then(Value::as_u64) != Some(1) {
        return Err("pose_json.version: must be 1".into());
    }
    let Some(camera) = obj.get("camera").and_then(Value::as_object) else {
        return Err("pose_json.camera: must be an object".into());
    };
    for key in ["position", "target"] {
        let valid = camera
            .get(key)
            .and_then(Value::as_array)
            .is_some_and(|arr| arr.len() == 3 && arr.iter().all(Value::is_number));
        if !valid {
            return Err(format!("pose_json.camera.{key}: must be [x, y, z]"));
        }
    }
    if !camera
        .get("fov")
        .and_then(Value::as_f64)
        .is_some_and(|fov| fov.is_finite() && (5.0..=150.0).contains(&fov))
    {
        return Err("pose_json.camera.fov: must be a number between 5 and 150".into());
    }
    let Some(actors) = obj.get("actors").and_then(Value::as_array) else {
        return Err("pose_json.actors: must be an array".into());
    };
    if actors.is_empty() {
        return Err("pose_json.actors: must contain at least one actor".into());
    }
    Ok(())
}

/// Extracts and validates images from a ZIP archive, rejecting path traversal, excessive size,
/// and non-image entries.
///
/// # Errors
///
/// Explains why the ZIP archive or an entry was rejected.
pub fn extract_zip_images(bytes: &[u8]) -> Result<Vec<(String, crate::picture::Imported)>, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| format!("zip: invalid archive: {error}"))?;
    if archive.len() > ZIP_ENTRIES_MAX {
        return Err(format!(
            "zip: too many entries ({}, at most {ZIP_ENTRIES_MAX})",
            archive.len()
        ));
    }
    let mut total: u64 = 0;
    let mut out = Vec::new();
    for idx in 0..archive.len() {
        let mut entry = archive
            .by_index(idx)
            .map_err(|error| format!("zip: entry {idx} unreadable: {error}"))?;
        let raw_name = entry
            .name()
            .map_err(|error| format!("zip: entry {idx} name invalid: {error}"))?
            .into_owned();
        if raw_name.contains('\\') || raw_name.starts_with('/') || entry.enclosed_name().is_none() {
            return Err(format!("zip: unsafe entry path `{raw_name}`"));
        }
        if entry.is_dir() || raw_name.starts_with("__MACOSX/") {
            continue;
        }
        let base = Path::new(&raw_name)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        if base.starts_with('.') {
            continue;
        }
        let mut buf = Vec::new();
        let limit = ZIP_UNCOMPRESSED_MAX.saturating_sub(total).saturating_add(1);
        entry
            .by_ref()
            .take(limit)
            .read_to_end(&mut buf)
            .map_err(|error| format!("zip: `{raw_name}` read failed: {error}"))?;
        total = total.saturating_add(u64::try_from(buf.len()).unwrap_or(u64::MAX));
        if total > ZIP_UNCOMPRESSED_MAX {
            return Err("zip: uncompressed size exceeds 64 MiB limit".into());
        }
        let imported = crate::picture::imported(&buf)
            .map_err(|error| format!("zip: `{raw_name}` is not a valid image: {error}"))?;
        out.push((raw_name, imported));
    }
    if out.is_empty() {
        return Err("zip: archive contains no images".into());
    }
    Ok(out)
}

fn read_pose(row: &Row) -> rusqlite::Result<Pose> {
    let pose_json: Option<String> = row.get("pose_json")?;
    let pose_json = pose_json
        .map(|text| {
            serde_json::from_str::<Value>(&text).map_err(|error| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                )
            })
        })
        .transpose()?;
    Ok(Pose {
        id: row.get("id")?,
        name: row.get("name")?,
        reading: row.get("reading")?,
        pose_json,
        tags: row.get("tags")?,
        openpose_image: row.get("openpose_image")?,
        depth_image: row.get("depth_image")?,
        normal_image: row.get("normal_image")?,
        preview_image: row.get("preview_image")?,
        created: row.get("created")?,
        updated: row.get("updated")?,
    })
}

fn check_control_images(conn: &Connection, images: [Option<i64>; 4]) -> Result<(), Refused> {
    for id in images.into_iter().flatten() {
        let exists: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM control_images WHERE id = ?1)",
            [id],
            |row| row.get(0),
        )?;
        if !exists {
            return Err(Refused::NotFound(format!("there is no control image {id}")));
        }
    }
    Ok(())
}

/// Lists poses matching `query` (words matched against name, reading, or tags), newest first.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn list(conn: &Connection, query: &str) -> Result<Vec<Pose>, Refused> {
    let mut stmt = conn.prepare(
        "SELECT id, name, reading, pose_json, tags, openpose_image, depth_image, normal_image, \
         preview_image, created, updated FROM poses ORDER BY updated DESC, id DESC",
    )?;
    let all: Vec<Pose> = stmt
        .query_map([], read_pose)?
        .collect::<rusqlite::Result<_>>()?;
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        return Ok(all);
    }
    Ok(all
        .into_iter()
        .filter(|pose| {
            let hay = format!(
                "{} {} {}",
                pose.name.to_lowercase(),
                pose.reading.to_lowercase(),
                pose.tags.to_lowercase()
            );
            words.iter().all(|w| hay.contains(w))
        })
        .collect())
}

/// Fetches a pose by `id`.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn get(conn: &Connection, id: i64) -> Result<Option<Pose>, Refused> {
    Ok(conn
        .query_row(
            "SELECT id, name, reading, pose_json, tags, openpose_image, depth_image, \
             normal_image, preview_image, created, updated FROM poses WHERE id = ?1",
            [id],
            read_pose,
        )
        .optional()?)
}

/// Creates a new pose.
///
/// # Errors
///
/// [`Refused::Conflict`] on duplicate name, [`Refused::NotFound`] on missing control image, or
/// [`Refused::Failed`] on database error.
pub fn create(conn: &Connection, input: &CreatePose, now: i64) -> Result<Pose, Refused> {
    let name = input.name.trim();
    let folded = fold_name(name);
    let exists: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM poses WHERE folded = ?1)",
        [&folded],
        |row| row.get(0),
    )?;
    if exists {
        return Err(Refused::Conflict(format!(
            "name: a pose named `{name}` already exists"
        )));
    }
    check_control_images(
        conn,
        [
            input.openpose_image,
            input.depth_image,
            input.normal_image,
            input.preview_image,
        ],
    )?;
    let pose_json = input
        .pose_json
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|error| Refused::Failed(error.to_string()))?;
    conn.execute(
        "INSERT INTO poses (name, folded, reading, pose_json, tags, openpose_image, depth_image, \
         normal_image, preview_image, created, updated) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
        params![
            name,
            folded,
            input.reading.trim(),
            pose_json,
            input.tags.trim(),
            input.openpose_image,
            input.depth_image,
            input.normal_image,
            input.preview_image,
            now,
        ],
    )?;
    let id = conn.last_insert_rowid();
    get(conn, id)?.ok_or_else(|| Refused::Failed("created pose disappeared".into()))
}

/// Generates a unique pose name based on `base` by appending ` (2)`, ` (3)`, etc. if needed.
///
/// # Errors
///
/// [`Refused::Failed`] when the database fails.
pub fn unique_name(conn: &Connection, base: &str) -> Result<String, Refused> {
    let base = base.trim();
    let base = if base.is_empty() {
        "Imported Pose"
    } else {
        base
    };
    let mut candidate = base.to_owned();
    for suffix in 2..1000 {
        let folded = fold_name(&candidate);
        let exists: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM poses WHERE folded = ?1)",
            [&folded],
            |row| row.get(0),
        )?;
        if !exists {
            return Ok(candidate);
        }
        candidate = format!("{base} ({suffix})");
    }
    Ok(candidate)
}

/// Updates pose `id` with `patch`.
///
/// # Errors
///
/// [`Refused::NotFound`], [`Refused::Conflict`], or [`Refused::Failed`].
pub fn update(conn: &Connection, id: i64, patch: &UpdatePose, now: i64) -> Result<Pose, Refused> {
    let Some(current) = get(conn, id)? else {
        return Err(Refused::NotFound(format!("there is no pose {id}")));
    };
    let name = patch
        .name
        .as_deref()
        .map_or(current.name.as_str(), str::trim);
    let folded = fold_name(name);
    let clash: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM poses WHERE folded = ?1 AND id <> ?2)",
        params![&folded, id],
        |row| row.get(0),
    )?;
    if clash {
        return Err(Refused::Conflict(format!(
            "name: a pose named `{name}` already exists"
        )));
    }
    let reading = patch
        .reading
        .as_deref()
        .map_or(current.reading.as_str(), str::trim);
    let tags = patch
        .tags
        .as_deref()
        .map_or(current.tags.as_str(), str::trim);
    let pose_json = match &patch.pose_json {
        Some(v) => v.clone(),
        None => current.pose_json,
    };
    let openpose_image = patch.openpose_image.unwrap_or(current.openpose_image);
    let depth_image = patch.depth_image.unwrap_or(current.depth_image);
    let normal_image = patch.normal_image.unwrap_or(current.normal_image);
    let preview_image = patch.preview_image.unwrap_or(current.preview_image);
    check_control_images(
        conn,
        [openpose_image, depth_image, normal_image, preview_image],
    )?;
    let pose_json_str = pose_json
        .as_ref()
        .map(serde_json::to_string)
        .transpose()
        .map_err(|error| Refused::Failed(error.to_string()))?;
    conn.execute(
        "UPDATE poses SET name = ?1, folded = ?2, reading = ?3, pose_json = ?4, tags = ?5, \
         openpose_image = ?6, depth_image = ?7, normal_image = ?8, preview_image = ?9, \
         updated = ?10 WHERE id = ?11",
        params![
            name,
            folded,
            reading,
            pose_json_str,
            tags,
            openpose_image,
            depth_image,
            normal_image,
            preview_image,
            now,
            id,
        ],
    )?;
    get(conn, id)?.ok_or_else(|| Refused::Failed("updated pose disappeared".into()))
}

/// Deletes pose `id`.
///
/// # Errors
///
/// [`Refused::NotFound`] when it does not exist, or [`Refused::Failed`].
pub fn delete(conn: &Connection, id: i64) -> Result<(), Refused> {
    let removed = conn.execute("DELETE FROM poses WHERE id = ?1", [id])?;
    if removed == 0 {
        return Err(Refused::NotFound(format!("there is no pose {id}")));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use serde_json::json;
    use std::io::Write as _;

    fn tiny_png() -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, 4, 4);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("header");
        writer
            .write_image_data(&[100u8; 4 * 4 * 3])
            .expect("pixels");
        writer.finish().expect("finish");
        out
    }

    fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut buf);
            let opts = zip::write::SimpleFileOptions::default();
            for (name, data) in entries {
                zip.start_file(*name, opts).expect("start");
                zip.write_all(data).expect("write");
            }
            zip.finish().expect("finish");
        }
        buf.into_inner()
    }

    #[test]
    fn filename_classification_routes_openpose_depth_normal_and_preview() {
        assert_eq!(classify_filename("pose_01.png"), MapSlot::Openpose);
        assert_eq!(classify_filename("dir/OpenPose_Map.PNG"), MapSlot::Openpose);
        assert_eq!(classify_filename("depth_map.png"), MapSlot::Depth);
        assert_eq!(classify_filename("normal_view.webp"), MapSlot::Normal);
        assert_eq!(classify_filename("render_preview.jpg"), MapSlot::Preview);
    }

    #[test]
    fn zip_extraction_accepts_images_and_rejects_traversal_or_non_images() {
        let png = tiny_png();
        let good = make_zip(&[
            ("openpose.png", &png),
            ("depth.png", &png),
            ("normal.png", &png),
            ("preview.png", &png),
        ]);
        let extracted = extract_zip_images(&good).expect("good zip");
        assert_eq!(extracted.len(), 4);

        let traversal = make_zip(&[("../evil.png", &png)]);
        assert!(extract_zip_images(&traversal).is_err());

        let non_image = make_zip(&[("readme.txt", b"not an image")]);
        assert!(extract_zip_images(&non_image).is_err());
    }

    #[test]
    fn pose_crud_and_search_work() {
        let conn = db::memory();
        let doc = json!({
            "version": 1,
            "camera": { "position": [0, 1.4, 3.0], "target": [0, 1.0, 0], "fov": 40 },
            "actors": [{ "id": "a1", "rig": "mannequin", "root": { "position": [0,0,0], "rotation": [0,0,0,1] }, "bones": {} }]
        });
        assert!(validate_pose_json(&doc).is_ok());

        let created = create(
            &conn,
            &CreatePose {
                name: "立ちポーズ".into(),
                reading: "たちぽーず".into(),
                pose_json: Some(doc),
                tags: "standing, full body".into(),
                openpose_image: None,
                depth_image: None,
                normal_image: None,
                preview_image: None,
            },
            100,
        )
        .expect("create");
        assert_eq!(created.name, "立ちポーズ");
        assert_eq!(list(&conn, "たち").expect("search").len(), 1);
        assert_eq!(list(&conn, "full body").expect("search tags").len(), 1);
        assert_eq!(list(&conn, "sitting").expect("search miss").len(), 0);

        let updated = update(
            &conn,
            created.id,
            &UpdatePose {
                tags: Some("standing, looking at viewer".into()),
                ..UpdatePose::default()
            },
            200,
        )
        .expect("update");
        assert_eq!(updated.tags, "standing, looking at viewer");

        delete(&conn, created.id).expect("delete");
        assert!(get(&conn, created.id).expect("get").is_none());
    }
}
