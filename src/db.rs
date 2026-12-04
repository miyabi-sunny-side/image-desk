//! The database of the desk: one SQLite file in the state directory, written ahead to a log
//! (WAL), and brought to the schema of this build by the steps of [`MIGRATIONS`].
use rusqlite::Connection;
use std::path::Path;

/// The database file in the state directory.
pub const FILE: &str = "image-desk.sqlite3";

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
