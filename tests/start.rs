//! The binary as it is started: where it listens, what it takes from its environment, its
//! command line and its settings, the database it keeps from one run to the next, and what it
//! cannot start with.
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{
    path::Path,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use server::{Server, command, spawn};

#[path = "support/server.rs"]
mod server;

/// The status and the body of what the server answers at `path`.
async fn get(server: &Server, path: &str) -> (u16, String) {
    let answer = reqwest::get(server.url(path))
        .await
        .expect("the server answers");
    let status = answer.status().as_u16();
    (status, answer.text().await.expect("the answer has a body"))
}

async fn info(server: &Server) -> Value {
    let (status, body) = get(server, "/api/info").await;
    assert_eq!(status, 200, "{body}");
    serde_json::from_str(&body).expect("the info is JSON")
}

fn journal_mode(database: &Path) -> String {
    Connection::open(database)
        .and_then(|conn| conn.pragma_query_value(None, "journal_mode", |row| row.get(0)))
        .expect("the database can be read")
}

#[tokio::test]
async fn without_settings_it_serves_and_keeps_its_database_across_restarts() {
    let home = tempfile::tempdir().unwrap();
    let database = home.path().join("state/image-desk/image-desk.sqlite3");
    for run in ["first", "second"] {
        let server = Server::start(home.path(), |_| {});
        assert_eq!(get(&server, "/healthz").await, (200, "ok\n".to_owned()));
        let (status, page) = get(&server, "/").await;
        assert_eq!(status, 200, "{run}");
        assert!(page.starts_with("<!doctype html>"), "{run}: {page}");
        assert_eq!(
            info(&server).await,
            json!({"version": env!("CARGO_PKG_VERSION"), "restricted_categories": false, "llm": false}),
            "{run}"
        );
        // as a crash would end it
        drop(server);

        assert_eq!(journal_mode(&database), "wal", "{run}");
        let conn = Connection::open(&database).unwrap();
        if run == "first" {
            conn.execute_batch("CREATE TABLE mark(run TEXT); INSERT INTO mark VALUES ('first');")
                .unwrap();
        } else {
            let mark: String = conn
                .query_row("SELECT run FROM mark", [], |row| row.get(0))
                .unwrap();
            assert_eq!(
                mark, "first",
                "the second run did not open the same database"
            );
        }
    }
    assert!(
        !home.path().join("config/image-desk").exists(),
        "a settings folder was made"
    );
}

#[tokio::test]
async fn the_places_and_the_switches_given_are_the_ones_used() {
    let home = tempfile::tempdir().unwrap();
    let settings = home.path().join("elsewhere/settings.yaml");
    let state = home.path().join("elsewhere/state");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    std::fs::write(&settings, "# every setting at its default\n").unwrap();

    let server = Server::start(home.path(), |command| {
        command
            .arg("--config")
            .arg(&settings)
            .arg("--state")
            .arg(&state)
            .env("IMAGE_DESK_RESTRICTED_CATEGORIES", "1");
    });
    let told = info(&server).await;
    assert_eq!(told["restricted_categories"], true, "{told}");
    drop(server);

    assert_eq!(journal_mode(&state.join("image-desk.sqlite3")), "wal");
    assert!(
        !home.path().join("state/image-desk").exists(),
        "the default state directory was used as well"
    );
}

#[test]
fn a_server_ends_with_what_started_it_though_it_is_never_dropped() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().to_owned();
    // a test that is killed, or aborts, drops nothing: its thread ends all the same
    let port = thread::spawn(move || {
        let server = Server::start(&path, |_| {});
        let port = server.port;
        std::mem::forget(server);
        port
    })
    .join()
    .unwrap();
    let deadline = Instant::now() + server::PATIENCE;
    while std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
        assert!(
            Instant::now() < deadline,
            "the server on {port} outlived its starter"
        );
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn version_names_the_package() {
    let home = tempfile::tempdir().unwrap();
    let ran = command(home.path()).arg("--version").output().unwrap();
    assert!(ran.status.success(), "{ran:?}");
    assert_eq!(
        String::from_utf8(ran.stdout).unwrap(),
        format!("image-desk {}\n", env!("CARGO_PKG_VERSION"))
    );
}

/// Runs the binary at home in `home`, as `configure` has it, which is to end at once without
/// serving. Answers with its exit code and what it said.
fn refused(home: &Path, configure: impl Fn(&mut Command)) -> (Option<i32>, String) {
    let log = home.join("refused.log");
    let mut command = command(home);
    configure(&mut command);
    let mut child = spawn(&mut command, &log);
    let deadline = Instant::now() + server::PATIENCE;
    let status = loop {
        if let Some(status) = child.try_wait().expect("the binary can be waited for") {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!(
                "it started: {}",
                std::fs::read_to_string(&log).unwrap_or_default()
            );
        }
        thread::sleep(Duration::from_millis(10));
    };
    let said = std::fs::read_to_string(&log).expect("the log can be read");
    (status.code(), said)
}

#[tokio::test]
async fn the_address_of_video_desk_an_earlier_version_took_is_passed_over() {
    let home = tempfile::tempdir().unwrap();
    for value in ["http://127.0.0.1:9", "yes", "video.example:5018"] {
        let server = Server::start(home.path(), |command| {
            command.env("IMAGE_DESK_VIDEO_DESK", value);
        });
        let told = info(&server).await;
        assert!(told.get("video_desk").is_none(), "{value}: {told}");
        let (status, _) = get(&server, "/api/video-desk/labels").await;
        assert_eq!(status, 404, "{value}: nothing is handed on");
    }
}

#[test]
fn an_invalid_port_or_switch_ends_the_start_naming_the_variable() {
    let home = tempfile::tempdir().unwrap();
    let mut cases: Vec<(&str, &str)> = [
        "",
        "0",
        "65536",
        "abc",
        "-1",
        "+5020",
        " 5020",
        "5020 ",
        "127.0.0.1:5020",
    ]
    .into_iter()
    .map(|port| ("PORT", port))
    .collect();
    cases.extend([
        ("IMAGE_DESK_RESTRICTED_CATEGORIES", ""),
        ("IMAGE_DESK_RESTRICTED_CATEGORIES", "maybe"),
    ]);
    for (name, value) in cases {
        let (code, said) = refused(home.path(), |command| {
            command.env(name, value);
        });
        assert_eq!(code, Some(1), "{name}={value:?}: {said}");
        assert!(said.contains(name), "{name}={value:?}: {said}");
    }
}

#[test]
fn settings_or_a_database_it_cannot_use_end_the_start_naming_the_file() {
    let home = tempfile::tempdir().unwrap();
    let missing = home.path().join("missing.yaml");
    let (code, said) = refused(home.path(), |command| {
        command.arg("--config").arg(&missing);
    });
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains(&missing.display().to_string()), "{said}");

    let settings = home.path().join("config/image-desk/config.yaml");
    std::fs::create_dir_all(settings.parent().unwrap()).unwrap();
    std::fs::write(&settings, "no_such_setting: 1\n").unwrap();
    let (code, said) = refused(home.path(), |_| {});
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains(&settings.display().to_string()), "{said}");
    assert!(said.contains("no_such_setting"), "{said}");

    // a catalog the settings add that is not there, or is no catalog
    std::fs::write(&settings, "catalogs: [more.yaml]\n").unwrap();
    let catalog = settings.with_file_name("more.yaml");
    for text in [None, Some("models: [{id: x}]\n")] {
        if let Some(text) = text {
            std::fs::write(&catalog, text).unwrap();
        }
        let (code, said) = refused(home.path(), |_| {});
        assert_eq!(code, Some(1), "{said}");
        assert!(said.contains(&catalog.display().to_string()), "{said}");
    }
    std::fs::remove_file(&settings).unwrap();

    // a database a newer build has brought to a schema this one does not know
    let database = home.path().join("state/image-desk/image-desk.sqlite3");
    std::fs::create_dir_all(database.parent().unwrap()).unwrap();
    Connection::open(&database)
        .unwrap()
        .pragma_update(None, "user_version", 1_000_000)
        .unwrap();
    let (code, said) = refused(home.path(), |_| {});
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains(&database.display().to_string()), "{said}");
    assert!(said.contains("schema 1000000"), "{said}");
}

#[test]
fn an_argument_it_does_not_know_is_told_with_the_usage() {
    let home = tempfile::tempdir().unwrap();
    let (code, said) = refused(home.path(), |command| {
        command.arg("--port").arg("5020");
    });
    assert_eq!(code, Some(2), "{said}");
    assert!(said.contains("--port"), "{said}");
    assert!(said.contains("usage: image-desk"), "{said}");
}

/// What the server answers to `method` at `path`, sent with `headers`: its status and body.
async fn ask(
    server: &Server,
    method: reqwest::Method,
    path: &str,
    headers: &[(&str, String)],
) -> (u16, String) {
    let mut request = reqwest::Client::new().request(method, server.url(path));
    for (name, value) in headers {
        request = request.header(*name, value);
    }
    let answer = request.send().await.expect("the server answers");
    let status = answer.status().as_u16();
    (status, answer.text().await.expect("the answer has a body"))
}

#[tokio::test]
async fn it_answers_the_names_it_is_opened_by_and_changes_nothing_for_another_site() {
    let home = tempfile::tempdir().unwrap();
    let server = Server::start(home.path(), |_| {});
    let port = server.port;
    let get = reqwest::Method::GET;
    let mut names = vec![format!("127.0.0.1:{port}"), format!("localhost:{port}")];
    if let Ok(machine) = std::fs::read_to_string("/proc/sys/kernel/hostname") {
        names.push(format!("{}:{port}", machine.trim()));
    }
    for host in names {
        let (status, body) =
            ask(&server, get.clone(), "/api/info", &[("host", host.clone())]).await;
        assert_eq!(status, 200, "{host}: {body}");
    }

    // a name that points at the desk for a while
    let rebound = format!("rebind.attacker.example:{port}");
    for (method, path) in [
        (get.clone(), "/api/info"),
        (reqwest::Method::PUT, "/api/civitai/key"),
    ] {
        let (status, body) = ask(&server, method, path, &[("host", rebound.clone())]).await;
        assert_eq!(status, 403, "{path}: {body}");
        assert!(body.contains("hosts"), "{body}");
    }

    // a change sent by a page of another site
    let own = format!("127.0.0.1:{port}");
    let (status, body) = ask(
        &server,
        reqwest::Method::POST,
        "/api/imports?name=x",
        &[
            ("host", own.clone()),
            ("origin", "http://evil.example".to_owned()),
            ("content-type", "text/plain".to_owned()),
        ],
    )
    .await;
    assert_eq!(status, 403, "{body}");
    // and by the desk's own page, or by a program
    for headers in [
        vec![
            ("origin", format!("http://{own}")),
            ("sec-fetch-site", "same-origin".to_owned()),
        ],
        vec![],
    ] {
        let (status, body) = ask(
            &server,
            reqwest::Method::POST,
            "/api/tags/dictionary/cancel",
            &headers,
        )
        .await;
        assert_eq!(status, 200, "{headers:?}: {body}");
    }
    let (status, _) = ask(&server, get, "/healthz", &[("host", rebound.clone())]).await;
    assert_eq!(status, 200, "whoever asks is told it runs");
    drop(server);
    let log = std::fs::read_to_string(home.path().join("server.log")).unwrap();
    assert_eq!(
        log.matches("rebind.attacker.example").count(),
        1,
        "told once: {log}"
    );
}
