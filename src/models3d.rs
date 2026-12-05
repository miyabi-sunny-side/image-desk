//! 3D character models: CRUD storage, magic-byte validation for `.glb` / `.fbx` / `.vrm`
//! imports, and 2-stage serial meshing -> auto-rigging state transitions.
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::poses::fold_name;
use crate::store::Refused;

/// Maximum length of a 3D model name, in characters.
pub const NAME_MAX: usize = 200;
/// Maximum size of an imported 3D model file (256 MiB).
pub const IMPORT_MAX: usize = 256 << 20;

/// A stored 3D model record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Model3d {
    pub id: i64,
    pub name: String,
    pub reading: String,
    pub character_id: Option<i64>,
    pub source_picture: Option<i64>,
    pub source_turnaround: Option<i64>,
    pub mesh_backend: String,
    pub rig_backend: String,
    pub format: String,
    pub rigged: bool,
    /// Whether `raw.glb` exists on disk (required for re-rigging). Populated by [`crate::jobs::Jobs`].
    #[serde(default)]
    pub has_raw: bool,
    pub state: String,
    pub error: Option<String>,
    pub created: i64,
    pub updated: i64,
}

/// Patch payload for `PATCH /api/models-3d/{id}`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateModel3d {
    pub name: Option<String>,
    pub reading: Option<String>,
    pub character_id: Option<Option<i64>>,
}

/// GLB chunk 0 type tag for the UTF-8 JSON scene header (`"JSON"` in little-endian).
const GLB_CHUNK_JSON: u32 = 0x4E4F_534A;

/// Parses only the first JSON chunk of a GLB container (12-byte header + chunk 0 of type `JSON`)
/// and reports whether the top-level `"skins"` array is present and non-empty.
fn glb_has_skins(bytes: &[u8]) -> bool {
    // 12-byte GLB header (magic, version, length) + 8-byte chunk 0 header (chunkLength, chunkType)
    if bytes.len() < 20 || &bytes[0..4] != b"glTF" {
        return false;
    }
    let chunk_len = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]) as usize;
    let chunk_type = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    if chunk_type != GLB_CHUNK_JSON {
        return false;
    }
    let Some(end) = 20usize.checked_add(chunk_len) else {
        return false;
    };
    let Some(json_slice) = bytes.get(20..end) else {
        return false;
    };
    let Ok(doc) = serde_json::from_slice::<serde_json::Value>(json_slice) else {
        return false;
    };
    doc.get("skins")
        .and_then(serde_json::Value::as_array)
        .is_some_and(|skins| !skins.is_empty())
}

/// Validates an uploaded 3D model filename and bytes against size limit (256 MiB), extension
/// (`.glb`, `.fbx`, `.vrm`), and leading magic bytes (`glTF` or `Kaydara FBX`).
/// Returns `(format, rigged_hint)`.
///
/// # Errors
///
/// Explains why the file was rejected.
pub fn validate_import(filename: &str, bytes: &[u8]) -> Result<(&'static str, bool), String> {
    if bytes.is_empty() {
        return Err("file is empty".into());
    }
    if bytes.len() > IMPORT_MAX {
        return Err("file exceeds 256 MiB limit".into());
    }
    let ext = Path::new(filename)
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match ext.as_str() {
        "glb" => {
            if !bytes.starts_with(b"glTF") {
                return Err("invalid GLB file: missing glTF magic header".into());
            }
            Ok(("glb", glb_has_skins(bytes)))
        }
        "vrm" => {
            if !bytes.starts_with(b"glTF") {
                return Err("invalid VRM file: missing glTF magic header".into());
            }
            Ok(("vrm", true))
        }
        "fbx" => {
            let binary_fbx = bytes.starts_with(b"Kaydara FBX Binary  \0");
            let ascii_fbx = bytes.starts_with(b"; FBX ");
            if !binary_fbx && !ascii_fbx {
                return Err("invalid FBX file: missing Kaydara FBX header".into());
            }
            Ok(("fbx", true))
        }
        _ => Err("unsupported 3D model format: expected .glb, .fbx, or .vrm".into()),
    }
}

const SELECT_COLS: &str = "id, name, reading, character_id, source_picture, source_turnaround, \
    mesh_backend, rig_backend, format, rigged, state, error, created, updated";

fn read_model(row: &Row) -> rusqlite::Result<Model3d> {
    let rigged: i64 = row.get("rigged")?;
    Ok(Model3d {
        id: row.get("id")?,
        name: row.get("name")?,
        reading: row.get("reading")?,
        character_id: row.get("character_id")?,
        source_picture: row.get("source_picture")?,
        source_turnaround: row.get("source_turnaround")?,
        mesh_backend: row.get("mesh_backend")?,
        rig_backend: row.get("rig_backend")?,
        format: row.get("format")?,
        rigged: rigged != 0,
        has_raw: false,
        state: row.get("state")?,
        error: row.get("error")?,
        created: row.get("created")?,
        updated: row.get("updated")?,
    })
}

fn check_character(conn: &Connection, character_id: Option<i64>) -> Result<(), Refused> {
    if let Some(cid) = character_id {
        let exists: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM characters WHERE id = ?1)",
            [cid],
            |row| row.get(0),
        )?;
        if !exists {
            return Err(Refused::NotFound(format!("there is no character {cid}")));
        }
    }
    Ok(())
}

/// Lists 3D models, optionally filtered by `character_id`, newest first.
///
/// # Errors
///
/// [`Refused::Failed`] on database error.
pub fn list(conn: &Connection, character_id: Option<i64>) -> Result<Vec<Model3d>, Refused> {
    if let Some(cid) = character_id {
        let mut stmt = conn.prepare(&format!(
            "SELECT {SELECT_COLS} FROM models_3d WHERE character_id = ?1 \
             ORDER BY updated DESC, id DESC"
        ))?;
        let rows = stmt
            .query_map([cid], read_model)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    } else {
        let mut stmt = conn.prepare(&format!(
            "SELECT {SELECT_COLS} FROM models_3d ORDER BY updated DESC, id DESC"
        ))?;
        let rows = stmt
            .query_map([], read_model)?
            .collect::<rusqlite::Result<_>>()?;
        Ok(rows)
    }
}

/// Fetches 3D model `id`.
///
/// # Errors
///
/// [`Refused::Failed`] on database error.
pub fn get(conn: &Connection, id: i64) -> Result<Option<Model3d>, Refused> {
    Ok(conn
        .query_row(
            &format!("SELECT {SELECT_COLS} FROM models_3d WHERE id = ?1"),
            [id],
            read_model,
        )
        .optional()?)
}

/// Generates a unique model name based on `base`.
///
/// # Errors
///
/// [`Refused::Failed`] on database error.
pub fn unique_name(conn: &Connection, base: &str) -> Result<String, Refused> {
    let base = base.trim();
    let base = if base.is_empty() {
        "Imported 3D Model"
    } else {
        base
    };
    let mut candidate = base.to_owned();
    for suffix in 2..1000 {
        let folded = fold_name(&candidate);
        let exists: bool = conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM models_3d WHERE folded = ?1)",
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

/// Input parameters for creating a generated 3D model job.
#[derive(Debug, Clone)]
pub struct NewGenerated<'a> {
    pub name: &'a str,
    pub reading: &'a str,
    pub character_id: Option<i64>,
    pub source_picture: Option<i64>,
    pub source_turnaround: Option<i64>,
    pub mesh_backend: &'a str,
    pub rig_backend: &'a str,
}

/// Inserts a newly queued 3D model generation job (`state = 'waiting'`).
///
/// # Errors
///
/// [`Refused::Conflict`] on duplicate name, [`Refused::NotFound`] on missing character, or
/// [`Refused::Failed`].
pub fn create_generated(
    conn: &Connection,
    input: &NewGenerated<'_>,
    now: i64,
) -> Result<Model3d, Refused> {
    let name = input.name.trim();
    let folded = fold_name(name);
    let exists: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM models_3d WHERE folded = ?1)",
        [&folded],
        |row| row.get(0),
    )?;
    if exists {
        return Err(Refused::Conflict(format!(
            "name: a 3D model named `{name}` already exists"
        )));
    }
    check_character(conn, input.character_id)?;
    let initial_format = if input.rig_backend == "unirig" {
        "fbx"
    } else {
        "glb"
    };
    conn.execute(
        "INSERT INTO models_3d (name, folded, reading, character_id, source_picture, \
         source_turnaround, mesh_backend, rig_backend, format, rigged, state, created, updated) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, 'waiting', ?10, ?10)",
        params![
            name,
            folded,
            input.reading.trim(),
            input.character_id,
            input.source_picture,
            input.source_turnaround,
            input.mesh_backend,
            input.rig_backend,
            initial_format,
            now,
        ],
    )?;
    let id = conn.last_insert_rowid();
    get(conn, id)?.ok_or_else(|| Refused::Failed("created model_3d disappeared".into()))
}

/// Inserts a directly imported 3D model (`state = 'ready'`).
///
/// # Errors
///
/// [`Refused::Conflict`] on duplicate name, [`Refused::NotFound`] on missing character, or
/// [`Refused::Failed`].
pub fn create_imported(
    conn: &Connection,
    name: &str,
    reading: &str,
    character_id: Option<i64>,
    format: &str,
    rigged: bool,
    now: i64,
) -> Result<Model3d, Refused> {
    let name = name.trim();
    let folded = fold_name(name);
    let exists: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM models_3d WHERE folded = ?1)",
        [&folded],
        |row| row.get(0),
    )?;
    if exists {
        return Err(Refused::Conflict(format!(
            "name: a 3D model named `{name}` already exists"
        )));
    }
    check_character(conn, character_id)?;
    conn.execute(
        "INSERT INTO models_3d (name, folded, reading, character_id, mesh_backend, rig_backend, \
         format, rigged, state, created, updated) \
         VALUES (?1, ?2, ?3, ?4, 'import', 'none', ?5, ?6, 'ready', ?7, ?7)",
        params![
            name,
            folded,
            reading.trim(),
            character_id,
            format,
            i64::from(rigged),
            now,
        ],
    )?;
    let id = conn.last_insert_rowid();
    get(conn, id)?.ok_or_else(|| Refused::Failed("imported model_3d disappeared".into()))
}

/// Updates name, reading, or linked `character_id` of 3D model `id`.
///
/// # Errors
///
/// [`Refused::NotFound`], [`Refused::Conflict`], or [`Refused::Failed`].
pub fn update(
    conn: &Connection,
    id: i64,
    patch: &UpdateModel3d,
    now: i64,
) -> Result<Model3d, Refused> {
    let Some(current) = get(conn, id)? else {
        return Err(Refused::NotFound(format!("there is no 3D model {id}")));
    };
    let name = patch
        .name
        .as_deref()
        .map_or(current.name.as_str(), str::trim);
    let folded = fold_name(name);
    let clash: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM models_3d WHERE folded = ?1 AND id <> ?2)",
        params![&folded, id],
        |row| row.get(0),
    )?;
    if clash {
        return Err(Refused::Conflict(format!(
            "name: a 3D model named `{name}` already exists"
        )));
    }
    let reading = patch
        .reading
        .as_deref()
        .map_or(current.reading.as_str(), str::trim);
    let character_id = patch.character_id.unwrap_or(current.character_id);
    check_character(conn, character_id)?;
    conn.execute(
        "UPDATE models_3d SET name = ?1, folded = ?2, reading = ?3, character_id = ?4, \
         updated = ?5 WHERE id = ?6",
        params![name, folded, reading, character_id, now, id],
    )?;
    get(conn, id)?.ok_or_else(|| Refused::Failed("updated model_3d disappeared".into()))
}

/// Deletes 3D model `id`.
///
/// # Errors
///
/// [`Refused::NotFound`] or [`Refused::Failed`].
pub fn delete(conn: &Connection, id: i64) -> Result<(), Refused> {
    let removed = conn.execute("DELETE FROM models_3d WHERE id = ?1", [id])?;
    if removed == 0 {
        return Err(Refused::NotFound(format!("there is no 3D model {id}")));
    }
    Ok(())
}

/// Queues Step 2 (re-rigging) with `rig_backend` (`unirig` or `make-it-animatable`).
/// Refuses models currently in an active processing state (`waiting`, `meshing`, `rigging`).
///
/// # Errors
///
/// [`Refused::NotFound`], [`Refused::Conflict`], or [`Refused::Failed`].
pub fn queue_rig(
    conn: &Connection,
    id: i64,
    rig_backend: &str,
    now: i64,
) -> Result<Model3d, Refused> {
    let Some(current) = get(conn, id)? else {
        return Err(Refused::NotFound(format!("there is no 3D model {id}")));
    };
    if matches!(current.state.as_str(), "waiting" | "meshing" | "rigging") {
        return Err(Refused::Conflict(format!(
            "3D model {id} is currently `{}` and cannot be re-rigged",
            current.state
        )));
    }
    conn.execute(
        "UPDATE models_3d SET rig_backend = ?1, state = 'rigging', error = NULL, updated = ?2 \
         WHERE id = ?3",
        params![rig_backend, now, id],
    )?;
    get(conn, id)?.ok_or_else(|| Refused::Failed("queued model_3d disappeared".into()))
}

/// Claims the next 3D model needing Step 1 (mesh generation).
///
/// # Errors
///
/// [`Refused::Failed`] on database error.
pub fn claim_next_meshing(conn: &Connection, now: i64) -> Result<Option<Model3d>, Refused> {
    let next = conn
        .query_row(
            &format!(
                "SELECT {SELECT_COLS} FROM models_3d WHERE state IN ('meshing', 'waiting') \
                 ORDER BY CASE state WHEN 'meshing' THEN 0 ELSE 1 END, id ASC LIMIT 1"
            ),
            [],
            read_model,
        )
        .optional()?;
    let Some(mut item) = next else {
        return Ok(None);
    };
    if item.state == "waiting" {
        conn.execute(
            "UPDATE models_3d SET state = 'meshing', updated = ?1 WHERE id = ?2",
            params![now, item.id],
        )?;
        "meshing".clone_into(&mut item.state);
        item.updated = now;
    }
    Ok(Some(item))
}

/// Completes Step 1 (`meshing`): transitions to `'rigging'` when a rig backend is set, or
/// `'ready'` when `rig_backend == 'none'`.
///
/// # Errors
///
/// [`Refused::NotFound`] or [`Refused::Failed`].
pub fn finish_meshing(conn: &Connection, id: i64, now: i64) -> Result<Model3d, Refused> {
    let Some(current) = get(conn, id)? else {
        return Err(Refused::NotFound(format!("there is no 3D model {id}")));
    };
    let next_state = if current.rig_backend == "none" {
        "ready"
    } else {
        "rigging"
    };
    conn.execute(
        "UPDATE models_3d SET state = ?1, error = NULL, updated = ?2 WHERE id = ?3",
        params![next_state, now, id],
    )?;
    get(conn, id)?.ok_or_else(|| Refused::Failed("updated model_3d disappeared".into()))
}

/// Claims the next 3D model needing Step 2 (`rigging`).
///
/// # Errors
///
/// [`Refused::Failed`] on database error.
pub fn claim_next_rigging(conn: &Connection) -> Result<Option<Model3d>, Refused> {
    Ok(conn
        .query_row(
            &format!(
                "SELECT {SELECT_COLS} FROM models_3d WHERE state = 'rigging' ORDER BY id ASC LIMIT 1"
            ),
            [],
            read_model,
        )
        .optional()?)
}

/// Completes Step 2 (`rigging`): marks `rigged = 1`, `format`, and `state = 'ready'`.
///
/// # Errors
///
/// [`Refused::NotFound`] or [`Refused::Failed`].
pub fn finish_rigging(
    conn: &Connection,
    id: i64,
    format: &str,
    now: i64,
) -> Result<Model3d, Refused> {
    conn.execute(
        "UPDATE models_3d SET format = ?1, rigged = 1, state = 'ready', error = NULL, \
         updated = ?2 WHERE id = ?3",
        params![format, now, id],
    )?;
    get(conn, id)?.ok_or_else(|| Refused::NotFound(format!("there is no 3D model {id}")))
}

/// Marks a 3D model job as failed (preserving any existing `raw.glb` on disk).
///
/// # Errors
///
/// [`Refused::Failed`] on database error.
pub fn fail(conn: &Connection, id: i64, error: &str, now: i64) -> Result<(), Refused> {
    conn.execute(
        "UPDATE models_3d SET state = 'failed', error = ?1, updated = ?2 WHERE id = ?3",
        params![error, now, id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn make_glb(json_str: &str, bin_payload: &[u8]) -> Vec<u8> {
        let mut json_bytes = json_str.as_bytes().to_vec();
        while !json_bytes.len().is_multiple_of(4) {
            json_bytes.push(b' ');
        }
        let mut bin_bytes = bin_payload.to_vec();
        while !bin_bytes.len().is_multiple_of(4) {
            bin_bytes.push(0);
        }
        let mut total = 12 + 8 + json_bytes.len();
        if !bin_bytes.is_empty() {
            total += 8 + bin_bytes.len();
        }
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(b"glTF");
        out.extend_from_slice(&2u32.to_le_bytes());
        out.extend_from_slice(&u32::try_from(total).expect("total").to_le_bytes());
        out.extend_from_slice(
            &u32::try_from(json_bytes.len())
                .expect("json len")
                .to_le_bytes(),
        );
        out.extend_from_slice(&GLB_CHUNK_JSON.to_le_bytes());
        out.extend_from_slice(&json_bytes);
        if !bin_bytes.is_empty() {
            out.extend_from_slice(
                &u32::try_from(bin_bytes.len())
                    .expect("bin len")
                    .to_le_bytes(),
            );
            out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
            out.extend_from_slice(&bin_bytes);
        }
        out
    }

    #[test]
    fn import_validation_checks_extension_and_magic_bytes() {
        let unrigged = make_glb(r#"{"asset":{"version":"2.0"}}"#, &[]);
        assert_eq!(validate_import("char.glb", &unrigged), Ok(("glb", false)));

        let rigged = make_glb(
            r#"{"asset":{"version":"2.0"},"skins":[{"joints":[0]}]}"#,
            &[],
        );
        assert_eq!(validate_import("char.glb", &rigged), Ok(("glb", true)));

        let empty_skins = make_glb(r#"{"asset":{"version":"2.0"},"skins":[]}"#, &[]);
        assert_eq!(
            validate_import("empty-skins.glb", &empty_skins),
            Ok(("glb", false)),
            "empty skins array is not rigged"
        );

        let bin_false_positive = make_glb(
            r#"{"asset":{"version":"2.0"}}"#,
            br#"random binary data "skins":[{"joints":[0]}] trailing"#,
        );
        assert_eq!(
            validate_import("bin-decoy.glb", &bin_false_positive),
            Ok(("glb", false)),
            "BIN chunk bytes containing \"skins\" must not false-positive"
        );

        let nested_name = make_glb(
            r#"{"asset":{"version":"2.0"},"meshes":[{"name":"\"skins\""}]}"#,
            &[],
        );
        assert_eq!(
            validate_import("mesh-name.glb", &nested_name),
            Ok(("glb", false)),
            "mesh name containing \"skins\" must not false-positive"
        );

        assert_eq!(
            validate_import("avatar.vrm", b"glTF\x02\x00\x00\x00"),
            Ok(("vrm", true))
        );
        assert_eq!(
            validate_import("rigged.fbx", b"Kaydara FBX Binary  \0\x1a\x00"),
            Ok(("fbx", true))
        );

        assert!(validate_import("bad.glb", b"not-gltf").is_err());
        assert!(validate_import("bad.fbx", b"not-fbx").is_err());
        assert!(validate_import("bad.obj", b"v 0 0 0").is_err());
        assert!(validate_import("empty.glb", b"").is_err());
    }

    #[test]
    fn models_3d_crud_character_on_delete_set_null_and_two_stage_pipeline() {
        let conn = db::memory();
        conn.execute(
            "INSERT INTO characters (name, folded, reading, memo, tags, description, created, updated) \
             VALUES ('Alice', 'alice', 'ありす', '', '', '', 10, 10)",
            [],
        )
        .unwrap();
        let char_id = conn.last_insert_rowid();

        let created = create_generated(
            &conn,
            &NewGenerated {
                name: "Alice 3D",
                reading: "ありす3d",
                character_id: Some(char_id),
                source_picture: Some(5),
                source_turnaround: None,
                mesh_backend: "trellis2",
                rig_backend: "unirig",
            },
            100,
        )
        .expect("create");
        assert_eq!(created.state, "waiting");
        assert_eq!(created.character_id, Some(char_id));
        assert_eq!(list(&conn, Some(char_id)).unwrap().len(), 1);

        // Step 1 -> Step 2 transition
        let m1 = claim_next_meshing(&conn, 110).unwrap().unwrap();
        assert_eq!(m1.state, "meshing");
        let after1 = finish_meshing(&conn, created.id, 120).unwrap();
        assert_eq!(after1.state, "rigging");

        let m2 = claim_next_rigging(&conn).unwrap().unwrap();
        assert_eq!(m2.id, created.id);
        let ready = finish_rigging(&conn, created.id, "fbx", 130).unwrap();
        assert_eq!(ready.state, "ready");
        assert!(ready.rigged);

        // Re-rigging with another backend
        let rerig = queue_rig(&conn, created.id, "make-it-animatable", 140).unwrap();
        assert_eq!(rerig.state, "rigging");
        assert_eq!(rerig.rig_backend, "make-it-animatable");

        // Deleting character sets character_id to NULL (ON DELETE SET NULL)
        conn.execute("DELETE FROM characters WHERE id = ?1", [char_id])
            .unwrap();
        let after_del = get(&conn, created.id).unwrap().unwrap();
        assert_eq!(after_del.character_id, None);

        delete(&conn, created.id).unwrap();
        assert!(get(&conn, created.id).unwrap().is_none());
    }

    #[test]
    fn queue_rig_rejects_missing_id_and_active_processing_states() {
        let conn = db::memory();
        assert!(matches!(
            queue_rig(&conn, 999, "unirig", 10),
            Err(Refused::NotFound(_))
        ));

        let created = create_generated(
            &conn,
            &NewGenerated {
                name: "Active Model",
                reading: "",
                character_id: None,
                source_picture: Some(1),
                source_turnaround: None,
                mesh_backend: "trellis2",
                rig_backend: "unirig",
            },
            10,
        )
        .unwrap();
        // Waiting cannot be overwritten into rigging
        assert!(matches!(
            queue_rig(&conn, created.id, "make-it-animatable", 20),
            Err(Refused::Conflict(_))
        ));

        // Meshing cannot be overwritten into rigging
        let _ = claim_next_meshing(&conn, 30).unwrap().unwrap();
        assert!(matches!(
            queue_rig(&conn, created.id, "make-it-animatable", 40),
            Err(Refused::Conflict(_))
        ));

        // Rigging cannot be overwritten into rigging again
        let _ = finish_meshing(&conn, created.id, 50).unwrap();
        assert!(matches!(
            queue_rig(&conn, created.id, "make-it-animatable", 60),
            Err(Refused::Conflict(_))
        ));
        let unchanged = get(&conn, created.id).unwrap().unwrap();
        assert_eq!(unchanged.rig_backend, "unirig");
        assert_eq!(unchanged.state, "rigging");

        // Failed can be retried with another backend
        fail(&conn, created.id, "boom", 70).unwrap();
        let retried = queue_rig(&conn, created.id, "make-it-animatable", 80).unwrap();
        assert_eq!(retried.state, "rigging");
        assert_eq!(retried.rig_backend, "make-it-animatable");
    }
}
