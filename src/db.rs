//! The database of the desk: one SQLite file in the state directory, written ahead to a log
//! (WAL), and brought to the schema of this build by the steps of [`MIGRATIONS`].
use rusqlite::Connection;
use std::path::Path;

/// The database file in the state directory.
pub const FILE: &str = image_desk_paths::in_state::DATABASE;

/// The steps from an empty database to the schema of this build, in order. The schema of a
/// database is the number of steps it has taken (`PRAGMA user_version`). A step that was
/// released is never changed: a change of the schema is a new step at the end.
const MIGRATIONS: &[&str] = &[
    // 1: the gachas and the finished pictures, and the jobs that draw them
    "
    -- this database among others: the prompts of its jobs are told apart by it
    CREATE TABLE desk (instance INTEGER NOT NULL);
    INSERT INTO desk (instance) VALUES (random());
    -- what pictures are drawn from: a model, the prompts, and the settings the catalog
    -- recommended when they were asked for
    CREATE TABLE orders (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        model TEXT NOT NULL,
        family TEXT NOT NULL,
        positive TEXT NOT NULL,
        negative TEXT NOT NULL,
        width INTEGER NOT NULL,
        height INTEGER NOT NULL,
        steps INTEGER NOT NULL,
        cfg REAL NOT NULL,
        sampler TEXT NOT NULL,
        scheduler TEXT NOT NULL,
        cut REAL NOT NULL,
        created INTEGER NOT NULL
    );
    -- a picture to draw of an order: a draft, a candidate of its gacha, or a finished one,
    -- asked for from a candidate (source); its file is named by its id and kind
    CREATE TABLE jobs (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        order_id INTEGER NOT NULL REFERENCES orders(id),
        kind TEXT NOT NULL CHECK (kind IN ('draft', 'final')),
        seed INTEGER NOT NULL,
        source INTEGER REFERENCES jobs(id) ON DELETE SET NULL,
        state TEXT NOT NULL
            CHECK (state IN ('waiting', 'running', 'done', 'failed', 'cancelled')),
        error TEXT,
        created INTEGER NOT NULL,
        started INTEGER,
        finished INTEGER
    );
    CREATE INDEX jobs_of_order ON jobs(order_id, kind);
    CREATE INDEX jobs_open ON jobs(state) WHERE state IN ('waiting', 'running');
    CREATE INDEX jobs_started ON jobs(started) WHERE started IS NOT NULL;
    CREATE INDEX jobs_source ON jobs(source);
    ",
    // 2: the user's own words for the tags of the dictionary, which win over it and outlast its
    // fetches: a Japanese name, its reading and a slot, each where it is given. A tag the
    // dictionary does not have is the user's own. What each is looked up by is kept beside it.
    "
    CREATE TABLE tag_overrides (
        name TEXT PRIMARY KEY,
        ja TEXT,
        reading TEXT,
        slot TEXT,
        -- the reading of ja when it is written in kana alone
        ja_reading TEXT,
        updated INTEGER NOT NULL
    );
    CREATE TABLE tag_override_terms (
        term TEXT NOT NULL,
        name TEXT NOT NULL REFERENCES tag_overrides(name) ON DELETE CASCADE,
        field INTEGER NOT NULL,
        place INTEGER NOT NULL,
        PRIMARY KEY (term, name, field, place)
    ) WITHOUT ROWID;
    CREATE INDEX tag_override_terms_of ON tag_override_terms(name);
    ",
    // 3: the prompts as the family of the model was sent them, beside those written; an order of
    // an earlier build was sent them as they were written
    "
    ALTER TABLE orders ADD COLUMN positive_sent TEXT;
    ALTER TABLE orders ADD COLUMN negative_sent TEXT;
    ",
    // 4: the history of the prompts gachas were asked for, one entry for each prompt however
    // often it was used, with what it was used with last (the gachas of earlier builds are
    // waiting to join it, and join it as the database is opened); and the user's prompt sets,
    // with what each is looked up by
    "
    CREATE TABLE prompt_history (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        -- what makes two prompts the same: see history::key
        key TEXT NOT NULL UNIQUE,
        positive TEXT NOT NULL,
        negative TEXT NOT NULL,
        -- what is searched: both prompts, in lowercase
        haystack TEXT NOT NULL,
        model TEXT NOT NULL,
        width INTEGER NOT NULL,
        height INTEGER NOT NULL,
        count INTEGER NOT NULL,
        seed INTEGER NOT NULL,
        -- the gacha it was asked for last, while it is there
        gacha INTEGER REFERENCES orders(id) ON DELETE SET NULL,
        uses INTEGER NOT NULL,
        first_used INTEGER NOT NULL,
        last_used INTEGER NOT NULL
    );
    CREATE INDEX prompt_history_by_use ON prompt_history(last_used DESC, id DESC);
    CREATE INDEX prompt_history_of_gacha ON prompt_history(gacha);
    CREATE TABLE prompt_history_pending (gacha INTEGER PRIMARY KEY);
    INSERT INTO prompt_history_pending (gacha)
        SELECT DISTINCT order_id FROM jobs WHERE kind = 'draft';
    CREATE TABLE prompt_sets (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        label TEXT NOT NULL,
        -- the label as labels are told apart: no two sets have the same
        folded TEXT NOT NULL UNIQUE,
        reading TEXT,
        body TEXT NOT NULL,
        created INTEGER NOT NULL,
        updated INTEGER NOT NULL
    );
    CREATE TABLE prompt_set_terms (
        term TEXT NOT NULL,
        set_id INTEGER NOT NULL REFERENCES prompt_sets(id) ON DELETE CASCADE,
        field INTEGER NOT NULL,
        place INTEGER NOT NULL,
        PRIMARY KEY (term, set_id, field, place)
    ) WITHOUT ROWID;
    CREATE INDEX prompt_set_terms_of ON prompt_set_terms(set_id);
    ",
    // 5: the LoRAs installed from Civitai, each with what its publisher tells of it and where
    // its fetch stands; the secrets of the user (the key of Civitai); and the LoRAs a gacha is
    // drawn with
    "
    CREATE TABLE loras (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        -- what a prompt writes it by: <lora:name>
        name TEXT NOT NULL UNIQUE,
        site TEXT NOT NULL,
        model_id INTEGER NOT NULL,
        version_id INTEGER NOT NULL UNIQUE,
        title TEXT NOT NULL,
        version TEXT NOT NULL,
        base_model TEXT NOT NULL,
        -- the family it is drawn with: NULL until the user or the base model tells
        family TEXT,
        -- JSON arrays
        trained_words TEXT NOT NULL,
        images TEXT NOT NULL,
        strength REAL NOT NULL,
        -- its path in the models folder of ComfyUI
        file TEXT NOT NULL UNIQUE,
        url TEXT NOT NULL,
        sha256 TEXT NOT NULL,
        size INTEGER NOT NULL,
        state TEXT NOT NULL
            CHECK (state IN ('waiting', 'fetching', 'ready', 'failed', 'stopped')),
        error TEXT,
        created INTEGER NOT NULL,
        updated INTEGER NOT NULL
    );
    CREATE TABLE secrets (name TEXT PRIMARY KEY, value TEXT NOT NULL);
    -- JSON: [{name, file, strength}]
    ALTER TABLE orders ADD COLUMN loras TEXT;
    ",
    // 6: the shelf of finished pictures: those of the gachas, those an edit model makes from
    // pictures of the shelf, and those the user brings (an import), which no order draws: the
    // jobs are made again so that a job may have no order, keeping their ids and numbering
    "
    ALTER TABLE orders ADD COLUMN kind TEXT NOT NULL DEFAULT 'gacha'
        CHECK (kind IN ('gacha', 'edit'));
    -- the pictures of the shelf an edit is made from, in the order its prompt counts them; one
    -- deleted since is still named
    CREATE TABLE order_inputs (
        order_id INTEGER NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
        position INTEGER NOT NULL,
        picture INTEGER NOT NULL,
        PRIMARY KEY (order_id, position)
    );
    CREATE INDEX order_inputs_picture ON order_inputs(picture);
    CREATE TEMP TABLE jobs_numbered AS SELECT seq FROM sqlite_sequence WHERE name = 'jobs';
    -- its own name in its sources, which the rename carries over
    CREATE TABLE jobs_next (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        order_id INTEGER REFERENCES orders(id),
        kind TEXT NOT NULL CHECK (kind IN ('draft', 'final')),
        seed INTEGER NOT NULL,
        source INTEGER REFERENCES jobs_next(id) ON DELETE SET NULL,
        state TEXT NOT NULL
            CHECK (state IN ('waiting', 'running', 'done', 'failed', 'cancelled')),
        error TEXT,
        created INTEGER NOT NULL,
        started INTEGER,
        finished INTEGER
    );
    INSERT INTO jobs_next (id, order_id, kind, seed, source, state, error, created, started,
                           finished)
        SELECT id, order_id, kind, seed, source, state, error, created, started, finished
        FROM jobs;
    DROP TABLE jobs;
    ALTER TABLE jobs_next RENAME TO jobs;
    DELETE FROM sqlite_sequence WHERE name = 'jobs' AND EXISTS (SELECT 1 FROM temp.jobs_numbered);
    INSERT INTO sqlite_sequence (name, seq)
        SELECT 'jobs', max(n.seq, coalesce((SELECT max(id) FROM jobs), 0))
        FROM temp.jobs_numbered n;
    DROP TABLE temp.jobs_numbered;
    CREATE INDEX jobs_of_order ON jobs(order_id, kind);
    CREATE INDEX jobs_open ON jobs(state) WHERE state IN ('waiting', 'running');
    CREATE INDEX jobs_started ON jobs(started) WHERE started IS NOT NULL;
    CREATE INDEX jobs_source ON jobs(source);
    -- a picture the user brought, as a finished picture of no order: its name and its size
    CREATE TABLE imports (
        job INTEGER PRIMARY KEY REFERENCES jobs(id) ON DELETE CASCADE,
        name TEXT NOT NULL,
        width INTEGER NOT NULL,
        height INTEGER NOT NULL
    );
    ",
    // 7: the edits in the history beside the gachas, each with the pictures it was made from
    // last; and the characters: a name, the prompts that draw one, and the pictures of the shelf
    // that show one, in their order, each with its role
    "
    ALTER TABLE prompt_history ADD COLUMN kind TEXT NOT NULL DEFAULT 'gacha'
        CHECK (kind IN ('gacha', 'edit'));
    -- JSON: the ids of the pictures
    ALTER TABLE prompt_history ADD COLUMN inputs TEXT;
    CREATE TABLE characters (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        -- the name as names are told apart, as the labels of the sets are: no two characters
        -- have the same
        folded TEXT NOT NULL UNIQUE,
        reading TEXT,
        memo TEXT NOT NULL,
        -- a prompt of tags, written the one way prompts are, and a description in words
        tags TEXT NOT NULL,
        description TEXT NOT NULL,
        voice_id TEXT,
        created INTEGER NOT NULL,
        updated INTEGER NOT NULL
    );
    -- a picture of the shelf, which is not deleted while a character holds it
    CREATE TABLE character_pictures (
        character_id INTEGER NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
        position INTEGER NOT NULL,
        picture INTEGER NOT NULL,
        role TEXT NOT NULL,
        PRIMARY KEY (character_id, position)
    );
    CREATE INDEX character_pictures_of ON character_pictures(picture);
    CREATE TABLE character_terms (
        term TEXT NOT NULL,
        character_id INTEGER NOT NULL REFERENCES characters(id) ON DELETE CASCADE,
        field INTEGER NOT NULL,
        place INTEGER NOT NULL,
        PRIMARY KEY (term, character_id, field, place)
    ) WITHOUT ROWID;
    CREATE INDEX character_terms_of ON character_terms(character_id);
    ",
    // 8: the inpaints: edits of one picture by a model that draws gachas, of what a mask
    // paints, at a strength; the mask is kept with its order
    "
    ALTER TABLE orders ADD COLUMN strength REAL;
    CREATE TABLE order_masks (
        order_id INTEGER PRIMARY KEY REFERENCES orders(id) ON DELETE CASCADE,
        png BLOB NOT NULL
    );
    ",
    // 9: the work of the tools: an edit of one picture by a tool of the catalogs (its id kept
    // as the model), which tells what it did and has no family
    "
    ALTER TABLE orders ADD COLUMN tool TEXT CHECK (tool IN ('upscale', 'cutout'));
    ",
    // 10: those who hold the queue, in the order they began to, kept across a restart
    "
    CREATE TABLE holds (
        position INTEGER PRIMARY KEY,
        by TEXT NOT NULL UNIQUE,
        reason TEXT NOT NULL,
        -- Unix seconds; until is NULL for a hold that lasts until it is lifted
        since INTEGER NOT NULL,
        until INTEGER
    );
    ",
    // 11: the user's templates of edits, each of a model and an instruction or of a tool, with
    // the pictures of the shelf it takes after the one it is applied to; the flows, templates in
    // their order; and the runs of the flows, each with the recipes of its steps as they were
    // when it was asked for, and the edit each step made
    "
    CREATE TABLE templates (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        -- the name as names are told apart: no two templates have the same
        folded TEXT NOT NULL UNIQUE,
        reading TEXT,
        -- a model that edits pictures and its instruction, or a tool (and the one chosen)
        model TEXT,
        prompt TEXT NOT NULL,
        tool TEXT CHECK (tool IN ('upscale', 'cutout')),
        tool_id TEXT,
        count INTEGER NOT NULL,
        created INTEGER NOT NULL,
        updated INTEGER NOT NULL,
        CHECK ((model IS NULL) <> (tool IS NULL))
    );
    -- a picture of the shelf, which is not deleted while a template takes it
    CREATE TABLE template_references (
        template_id INTEGER NOT NULL REFERENCES templates(id) ON DELETE CASCADE,
        position INTEGER NOT NULL,
        picture INTEGER NOT NULL,
        PRIMARY KEY (template_id, position)
    );
    CREATE INDEX template_references_of ON template_references(picture);
    CREATE TABLE flows (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        folded TEXT NOT NULL UNIQUE,
        reading TEXT,
        created INTEGER NOT NULL,
        updated INTEGER NOT NULL
    );
    -- a template, which is not deleted while a flow takes it
    CREATE TABLE flow_steps (
        flow_id INTEGER NOT NULL REFERENCES flows(id) ON DELETE CASCADE,
        position INTEGER NOT NULL,
        template_id INTEGER NOT NULL REFERENCES templates(id),
        PRIMARY KEY (flow_id, position)
    );
    CREATE INDEX flow_steps_of ON flow_steps(template_id);
    CREATE TABLE flow_runs (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        flow_id INTEGER REFERENCES flows(id) ON DELETE SET NULL,
        -- the name of the flow when it was run
        name TEXT NOT NULL,
        -- the picture of the shelf it began from
        picture INTEGER NOT NULL,
        -- JSON: each step's template, name, recipe (its first input made by the step before)
        -- and seeds
        steps TEXT NOT NULL,
        state TEXT NOT NULL CHECK (state IN ('running', 'done', 'failed', 'cancelled')),
        error TEXT,
        created INTEGER NOT NULL,
        updated INTEGER NOT NULL
    );
    CREATE INDEX flow_runs_running ON flow_runs(state) WHERE state = 'running';
    -- the edit each step of a run made, and the picture it handed on
    CREATE TABLE flow_run_steps (
        run_id INTEGER NOT NULL REFERENCES flow_runs(id) ON DELETE CASCADE,
        position INTEGER NOT NULL,
        order_id INTEGER REFERENCES orders(id) ON DELETE SET NULL,
        picture INTEGER,
        PRIMARY KEY (run_id, position)
    );
    CREATE INDEX flow_run_steps_of ON flow_run_steps(order_id);
    ",
    // 12: the album: finished pictures of the shelf the user keeps, each since when, which are
    // not deleted while they are in it; and the labels, each on any of them
    "
    CREATE TABLE album (
        picture INTEGER PRIMARY KEY REFERENCES jobs(id),
        added INTEGER NOT NULL
    );
    CREATE INDEX album_by_added ON album(added DESC, picture DESC);
    CREATE TABLE labels (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        -- the name as names are told apart: no two labels have the same
        folded TEXT NOT NULL UNIQUE,
        reading TEXT,
        created INTEGER NOT NULL,
        updated INTEGER NOT NULL
    );
    CREATE TABLE album_labels (
        picture INTEGER NOT NULL REFERENCES album(picture) ON DELETE CASCADE,
        label_id INTEGER NOT NULL REFERENCES labels(id) ON DELETE CASCADE,
        PRIMARY KEY (picture, label_id)
    ) WITHOUT ROWID;
    CREATE INDEX album_labels_of ON album_labels(label_id);
    ",
    // 13: the inbox: pictures another tool handed in, with who sent each, what they ask and
    // where it came from, as they told it, until the user takes or throws it away
    "
    CREATE TABLE inbox (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        sender TEXT NOT NULL,
        note TEXT NOT NULL,
        source TEXT,
        name TEXT,
        width INTEGER NOT NULL,
        height INTEGER NOT NULL,
        received INTEGER NOT NULL
    );
    ",
    // 14: how each step of a run ended, kept as it ended: a picture it made may be deleted
    // since, and its edit with it; the steps of the runs of earlier builds are told by what is
    // left of them
    "
    ALTER TABLE flow_run_steps ADD COLUMN state TEXT
        CHECK (state IN ('done', 'failed', 'cancelled'));
    UPDATE flow_run_steps SET state = 'done' WHERE picture IS NOT NULL;
    UPDATE flow_run_steps SET state =
        (SELECT r.state FROM flow_runs r WHERE r.id = flow_run_steps.run_id)
        WHERE picture IS NULL AND
        (SELECT r.state FROM flow_runs r WHERE r.id = flow_run_steps.run_id)
        IN ('failed', 'cancelled');
    ",
    // 15: the category of a prompt set, so presets are browsed by kind
    "
    ALTER TABLE prompt_sets ADD COLUMN category TEXT NOT NULL DEFAULT 'other'
        CHECK (category IN ('character', 'composition', 'pose', 'style', 'other'));
    ",
    // 16: ControlNet guidance images (kept apart from the shelf) and per-order ControlNet slots
    "
    CREATE TABLE control_images (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        sha256 TEXT NOT NULL UNIQUE,
        width INTEGER NOT NULL,
        height INTEGER NOT NULL,
        created INTEGER NOT NULL
    );
    CREATE TABLE order_controlnets (
        order_id INTEGER NOT NULL REFERENCES orders(id) ON DELETE CASCADE,
        position INTEGER NOT NULL,
        controlnet TEXT NOT NULL,
        mode TEXT NOT NULL,
        image_id INTEGER NOT NULL REFERENCES control_images(id),
        strength REAL NOT NULL,
        start_percent REAL NOT NULL,
        end_percent REAL NOT NULL,
        PRIMARY KEY (order_id, position)
    );
    CREATE INDEX order_controlnets_image ON order_controlnets(image_id);
    ",
    // 17: 3D poses with control maps and optional Illustrious/SDXL auxiliary tags
    "
    CREATE TABLE poses (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        folded TEXT NOT NULL UNIQUE,
        reading TEXT NOT NULL DEFAULT '',
        pose_json TEXT,
        tags TEXT NOT NULL DEFAULT '',
        openpose_image INTEGER REFERENCES control_images(id) ON DELETE SET NULL,
        depth_image INTEGER REFERENCES control_images(id) ON DELETE SET NULL,
        normal_image INTEGER REFERENCES control_images(id) ON DELETE SET NULL,
        preview_image INTEGER REFERENCES control_images(id) ON DELETE SET NULL,
        created INTEGER NOT NULL,
        updated INTEGER NOT NULL
    );
    ",
    // 18: 360-degree turnarounds (+ VGGT geometry estimation) and async SAM 3D Body pose extraction
    "
    CREATE TABLE turnarounds (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        source_picture INTEGER NOT NULL,
        state TEXT NOT NULL CHECK (state IN ('waiting', 'running', 'done', 'failed', 'cancelled')),
        video_file TEXT,
        frames_json TEXT NOT NULL DEFAULT '[]',
        frame_count INTEGER NOT NULL DEFAULT 12,
        cutout INTEGER NOT NULL DEFAULT 0,
        run_vggt INTEGER NOT NULL DEFAULT 1,
        vggt_state TEXT NOT NULL DEFAULT 'idle' CHECK (vggt_state IN ('idle', 'waiting', 'running', 'done', 'failed', 'cancelled')),
        vggt_cameras_file TEXT,
        vggt_pointcloud_file TEXT,
        error TEXT,
        created INTEGER NOT NULL,
        updated INTEGER NOT NULL
    );
    CREATE INDEX turnarounds_open ON turnarounds(state, vggt_state);
    CREATE TABLE pose_extractions (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        source_picture INTEGER NOT NULL,
        name TEXT NOT NULL,
        state TEXT NOT NULL CHECK (state IN ('waiting', 'running', 'done', 'failed', 'cancelled')),
        pose_id INTEGER REFERENCES poses(id) ON DELETE SET NULL,
        error TEXT,
        created INTEGER NOT NULL,
        updated INTEGER NOT NULL
    );
    CREATE INDEX pose_extractions_open ON pose_extractions(state);
    ",
    // 19: 3D character models (mesh generation + UniRig / Make-It-Animatable auto-rigging + import)
    "
    CREATE TABLE models_3d (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL,
        folded TEXT NOT NULL UNIQUE,
        reading TEXT NOT NULL DEFAULT '',
        character_id INTEGER REFERENCES characters(id) ON DELETE SET NULL,
        source_picture INTEGER,
        source_turnaround INTEGER REFERENCES turnarounds(id) ON DELETE SET NULL,
        mesh_backend TEXT CHECK (mesh_backend IN ('trellis2', 'hunyuan3d', 'import')),
        rig_backend TEXT CHECK (rig_backend IN ('unirig', 'make-it-animatable', 'none')),
        format TEXT NOT NULL CHECK (format IN ('glb', 'fbx', 'vrm')),
        rigged INTEGER NOT NULL DEFAULT 0,
        state TEXT NOT NULL CHECK (state IN ('waiting', 'meshing', 'rigging', 'ready', 'failed', 'cancelled')),
        error TEXT,
        created INTEGER NOT NULL,
        updated INTEGER NOT NULL
    );
    CREATE INDEX models_3d_character ON models_3d(character_id);
    CREATE INDEX models_3d_open ON models_3d(state);
    ",
    // 20: optional per-run tool parameters (cutout background, upscale scale/creativity) and
    // turnaround seed
    "
    ALTER TABLE orders ADD COLUMN tool_options TEXT;
    ALTER TABLE turnarounds ADD COLUMN seed INTEGER;
    ",
    // 21: optional per-order and per-template edit options (Ideogram 4.6 Magic Prompt / Snapback)
    "
    ALTER TABLE orders ADD COLUMN edit_options TEXT;
    ALTER TABLE templates ADD COLUMN edit_options TEXT;
    ",
];

/// Opens the database at `path`, made if it is not there, in WAL mode, and brings it to the
/// schema of this build.
///
/// # Errors
///
/// Tells, with the path, why the file is no database the desk can use: it is something else,
/// it is of a newer build, or a step to the schema of this build failed.
pub fn open(path: &Path) -> Result<Connection, String> {
    let told = |error: rusqlite::Error| format!("{}: {error}", path.display());
    let mut conn = Connection::open(path).map_err(told)?;
    let mode: String = conn
        .pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get(0))
        .map_err(told)?;
    if !mode.eq_ignore_ascii_case("wal") {
        return Err(format!(
            "{}: the journal is kept in {mode} mode, not WAL",
            path.display()
        ));
    }
    // what WAL makes safe; the foreign keys of later schemas are kept
    conn.pragma_update(None, "synchronous", "NORMAL")
        .map_err(told)?;
    conn.pragma_update(None, "foreign_keys", true)
        .map_err(told)?;
    migrate(&mut conn, MIGRATIONS).map_err(|error| format!("{}: {error}", path.display()))?;
    crate::history::settle(&mut conn).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(conn)
}

/// A database of the schema of this build in memory, for the tests of what keeps its data in
/// it.
#[cfg(test)]
#[must_use]
pub(crate) fn memory() -> Connection {
    let mut conn = Connection::open_in_memory().expect("a database in memory");
    conn.pragma_update(None, "foreign_keys", true)
        .expect("foreign keys are kept");
    migrate(&mut conn, MIGRATIONS).expect("the schema of this build");
    conn
}

/// Takes the `steps` a database at schema n has not taken yet, from step n on, each with the
/// schema it brings in one transaction. Answers with the schema it is at. A database at a
/// schema beyond the steps (written by a newer build) is refused as it is.
fn migrate(conn: &mut Connection, steps: &[&str]) -> Result<usize, String> {
    let at: i64 = conn
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|error| error.to_string())?;
    let at = usize::try_from(at)
        .ok()
        .filter(|at| *at <= steps.len())
        .ok_or_else(|| {
            format!(
                "the database is at schema {at}, which this build of image-desk does not know \
                 (it knows schema {} at most)",
                steps.len()
            )
        })?;
    for (taken, step) in steps.iter().enumerate().skip(at) {
        let schema = taken + 1;
        let failed =
            |error: rusqlite::Error| format!("the step to schema {schema} failed: {error}");
        let tx = conn.transaction().map_err(failed)?;
        tx.execute_batch(step).map_err(failed)?;
        tx.execute_batch(&format!("PRAGMA user_version = {schema};"))
            .map_err(failed)?;
        tx.commit().map_err(failed)?;
    }
    Ok(steps.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEPS: &[&str] = &[
        "CREATE TABLE first(id INTEGER PRIMARY KEY);",
        "CREATE TABLE second(id INTEGER PRIMARY KEY);",
    ];

    fn schema(conn: &Connection) -> i64 {
        conn.pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap()
    }

    fn tables(conn: &Connection) -> Vec<String> {
        let mut found = conn
            .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name")
            .unwrap();
        found
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }

    #[test]
    fn a_new_database_takes_every_step_in_order() {
        let mut conn = Connection::open_in_memory().unwrap();
        assert_eq!(migrate(&mut conn, STEPS), Ok(2));
        assert_eq!(schema(&conn), 2);
        assert_eq!(tables(&conn), ["first", "second"]);
    }

    #[test]
    fn a_database_takes_only_the_steps_it_has_not_taken() {
        let mut conn = Connection::open_in_memory().unwrap();
        assert_eq!(migrate(&mut conn, &STEPS[..1]), Ok(1));
        // a step already taken would fail if it were taken again
        assert_eq!(migrate(&mut conn, STEPS), Ok(2));
        assert_eq!(migrate(&mut conn, STEPS), Ok(2));
        assert_eq!(tables(&conn), ["first", "second"]);
    }

    #[test]
    fn a_failing_step_leaves_the_database_at_the_step_before() {
        let mut conn = Connection::open_in_memory().unwrap();
        let steps = [
            STEPS[0],
            "CREATE TABLE half(id INTEGER); CREATE TABLE broken(;",
        ];
        let error = migrate(&mut conn, &steps).unwrap_err();
        assert!(error.contains("schema 2"), "{error}");
        assert_eq!(schema(&conn), 1);
        assert_eq!(tables(&conn), ["first"]);
    }

    #[test]
    fn a_database_of_a_newer_build_is_refused_untouched() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", 3).unwrap();
        let error = migrate(&mut conn, STEPS).unwrap_err();
        assert!(error.contains("schema 3"), "{error}");
        assert_eq!(schema(&conn), 3);
        assert!(tables(&conn).is_empty(), "a step was taken");
    }

    #[test]
    fn the_gachas_of_an_earlier_build_join_the_history_as_it_is_opened() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        {
            let mut conn = Connection::open(&path).unwrap();
            migrate(&mut conn, &MIGRATIONS[..3]).unwrap();
            conn.execute_batch(
                "INSERT INTO orders (id, model, family, positive, negative, width, height, steps, \
                 cfg, sampler, scheduler, cut, created) VALUES \
                 (1, 'one', 'anima', 'a lighthouse', 'blurry', 832, 1216, 8, 1, 'euler', 'simple', \
                  0.4, 100), \
                 (2, 'one', 'anima', 'a lighthouse', 'blurry', 832, 1216, 8, 1, 'euler', 'simple', \
                  0.4, 200);
                 INSERT INTO jobs (order_id, kind, seed, state, created) VALUES \
                 (1, 'draft', 5, 'done', 100), (1, 'draft', 6, 'done', 100), \
                 (2, 'final', 9, 'done', 200);",
            )
            .unwrap();
        }
        let conn = open(&path).unwrap();
        let entries = crate::history::search(&conn, "", None, 0, 10).unwrap();
        assert_eq!(
            entries.len(),
            1,
            "the gacha; an order of a finished picture alone is none"
        );
        assert_eq!(
            (
                entries[0].positive.as_str(),
                entries[0].count,
                entries[0].seed,
                entries[0].last_used
            ),
            ("a lighthouse", 2, 5, 100)
        );
        drop(conn);
        let conn = open(&path).unwrap();
        assert_eq!(
            crate::history::search(&conn, "", None, 0, 10).unwrap()[0].uses,
            1,
            "once"
        );
    }

    #[test]
    fn the_jobs_kept_before_the_shelf_keep_their_ids_their_sources_and_their_numbering() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        // the step before the shelf
        let before = 5;
        migrate(&mut conn, &MIGRATIONS[..before]).unwrap();
        conn.execute_batch(
            "INSERT INTO orders (model, family, positive, negative, width, height, steps, cfg, \
             sampler, scheduler, cut, created) \
             VALUES ('one', 'anima', 'sky', '', 512, 512, 8, 1.0, 'euler', 'simple', 0.4, 1);
             INSERT INTO jobs (order_id, kind, seed, state, created) VALUES (1, 'draft', 7, 'done', 2);
             INSERT INTO jobs (order_id, kind, seed, source, state, created) \
             VALUES (1, 'final', 7, 1, 'done', 3);
             INSERT INTO jobs (order_id, kind, seed, state, created) VALUES (1, 'draft', 8, 'done', 4);
             DELETE FROM jobs WHERE id = 3;",
        )
        .unwrap();
        migrate(&mut conn, MIGRATIONS).unwrap();
        let jobs: Vec<(i64, Option<i64>, String)> = conn
            .prepare("SELECT id, source, kind FROM jobs ORDER BY id")
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            jobs,
            [(1, None, "draft".into()), (2, Some(1), "final".into())]
        );
        let kind: String = conn
            .query_row("SELECT kind FROM orders WHERE id = 1", [], |row| row.get(0))
            .unwrap();
        assert_eq!(kind, "gacha");
        // an id once given is not given again, and a job may have no order
        conn.execute(
            "INSERT INTO jobs (kind, seed, state, created) VALUES ('final', 0, 'done', 5)",
            [],
        )
        .unwrap();
        assert_eq!(conn.last_insert_rowid(), 4);
        // the source still names the jobs table, and still lets go of a job deleted
        conn.execute("DELETE FROM jobs WHERE id = 1", []).unwrap();
        let source: Option<i64> = conn
            .query_row("SELECT source FROM jobs WHERE id = 2", [], |row| row.get(0))
            .unwrap();
        assert_eq!(source, None);
        assert!(!tables(&conn).iter().any(|table| table.contains("next")));
    }

    #[test]
    fn the_steps_of_the_runs_of_an_earlier_build_are_told_how_they_ended() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        // the step before the steps of the runs kept how they ended
        migrate(&mut conn, &MIGRATIONS[..13]).unwrap();
        conn.execute_batch(
            "INSERT INTO flow_runs (name, picture, steps, state, created, updated) \
             VALUES ('done', 1, '[]', 'done', 1, 1), ('stopped', 1, '[]', 'cancelled', 1, 1), \
             ('going', 1, '[]', 'running', 1, 1);
             INSERT INTO flow_run_steps (run_id, position, picture) VALUES (1, 0, 7), (1, 1, 8), \
             (2, 0, 9), (2, 1, NULL), (3, 0, NULL);",
        )
        .unwrap();
        migrate(&mut conn, MIGRATIONS).unwrap();
        let states: Vec<Option<String>> = conn
            .prepare("SELECT state FROM flow_run_steps ORDER BY run_id, position")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let states: Vec<Option<&str>> = states.iter().map(Option::as_deref).collect();
        assert_eq!(
            states,
            [
                Some("done"),
                Some("done"),
                Some("done"),
                Some("cancelled"),
                None
            ],
            "the one still going is told by its pictures"
        );
    }

    #[test]
    fn existing_prompt_sets_default_to_other_category_on_migration() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        migrate(&mut conn, &MIGRATIONS[..14]).unwrap();
        conn.execute(
            "INSERT INTO prompt_sets (label, folded, reading, body, created, updated) \
             VALUES ('Seaside', 'seaside', NULL, 'sky, ocean', 1, 1)",
            [],
        )
        .unwrap();
        migrate(&mut conn, MIGRATIONS).unwrap();
        let category: String = conn
            .query_row(
                "SELECT category FROM prompt_sets WHERE label = 'Seaside'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(category, "other");
    }

    #[test]
    fn the_file_is_made_in_wal_mode_and_opened_again_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        let conn = open(&path).unwrap();
        conn.execute_batch("CREATE TABLE kept(id INTEGER); INSERT INTO kept VALUES (7);")
            .unwrap();
        drop(conn);

        let conn = open(&path).unwrap();
        let mode: String = conn
            .pragma_query_value(None, "journal_mode", |row| row.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
        let kept: i64 = conn
            .query_row("SELECT id FROM kept", [], |row| row.get(0))
            .unwrap();
        assert_eq!(kept, 7);
    }

    #[test]
    fn a_file_that_is_no_database_is_refused_with_its_path() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(FILE);
        std::fs::write(
            &path,
            "not a database, but long enough to have a header of one",
        )
        .unwrap();
        let error = open(&path).unwrap_err();
        assert!(error.contains(&path.display().to_string()), "{error}");
    }
}
