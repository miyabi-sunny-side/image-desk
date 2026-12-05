//! The tag dictionary of the binary: fetched from the sources its settings pin (a stand-in
//! publishes a few harmless words), looked up by romaji, kana and English, kept from the
//! restricted categories unless they are turned on, overridden by the user, and left as it was
//! when a fetch is stopped, fails, or is cut off by the end of the desk.
use serde_json::{Value, json};
use std::{
    path::Path,
    time::{Duration, Instant},
};

use publisher::Route;
use server::Server;

#[path = "support/publisher.rs"]
mod publisher;
#[path = "support/server.rs"]
mod server;
#[path = "support/sources.rs"]
mod sources;

/// A minimal catalog covering the four drawing families used by prompt-preview tests.
fn test_catalog() -> String {
    let sum = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    format!(
        "\
files:
  diffusion_models/anima.safetensors:
    url: https://example.com/anima.safetensors
    sha256: {sum}
    size: 100
    role: model
  diffusion_models/krea.safetensors:
    url: https://example.com/krea.safetensors
    sha256: {sum}
    size: 100
    role: model
  diffusion_models/moss.safetensors:
    url: https://example.com/moss.safetensors
    sha256: {sum}
    size: 100
    role: model
  checkpoints/xl.safetensors:
    url: https://example.com/xl.safetensors
    sha256: {sum}
    size: 100
    role: model
  text_encoders/te.safetensors:
    url: https://example.com/te.safetensors
    sha256: {sum}
    size: 100
    role: text_encoder
  vae/vae.safetensors:
    url: https://example.com/vae.safetensors
    sha256: {sum}
    size: 100
    role: vae
models:
  - id: anima-turbo-v1.2
    family: anima
    name: Anima Turbo
    files:
      - path: diffusion_models/anima.safetensors
      - path: text_encoders/te.safetensors
      - path: vae/vae.safetensors
    recommended: {{width: 1024, height: 1024, steps: 20, cfg: 4, sampler: er_sde, scheduler: simple}}
    gacha: {{cut: 0.4}}
  - id: illustrious-xl-v2.0
    family: sdxl
    name: Illustrious XL
    files:
      - path: checkpoints/xl.safetensors
    recommended: {{width: 1024, height: 1024, steps: 20, cfg: 5, sampler: euler, scheduler: normal}}
    gacha: {{cut: 0.3}}
  - id: krea2-turbo
    family: krea2
    name: Krea 2 Turbo
    files:
      - path: diffusion_models/krea.safetensors
      - path: text_encoders/te.safetensors
      - path: vae/vae.safetensors
    recommended: {{width: 1024, height: 1024, steps: 8, cfg: 1, sampler: euler, scheduler: simple}}
    gacha: {{cut: 0.5}}
  - id: moss-image-sft
    family: moss-image
    name: MOSS-Image SFT
    files:
      - path: diffusion_models/moss.safetensors
      - path: text_encoders/te.safetensors
      - path: vae/vae.safetensors
    recommended: {{width: 1024, height: 1024, steps: 20, cfg: 4, sampler: euler, scheduler: simple}}
    gacha: {{cut: 0.4}}
"
    )
}

/// The binary at home in `home`, its settings pinning the tag dictionary to `pins`, the
/// restricted categories `on` or off.
fn start(home: &Path, pins: &str, on: bool) -> Server {
    let folder = home.join("settings");
    std::fs::create_dir_all(&folder).expect("the settings folder can be made");
    std::fs::write(folder.join("tags.yaml"), pins).expect("the pins can be written");
    std::fs::write(folder.join("catalog.yaml"), test_catalog())
        .expect("the catalog can be written");
    let settings = folder.join("config.yaml");
    std::fs::write(
        &settings,
        "tag_sources: tags.yaml\ncatalogs:\n  - catalog.yaml\n",
    )
    .expect("the settings can be written");
    Server::start(home, |command| {
        command.arg("--config").arg(&settings);
        if on {
            command.env("IMAGE_DESK_RESTRICTED_CATEGORIES", "on");
        }
    })
}

async fn get(server: &Server, path: &str) -> (u16, Value) {
    let answer = reqwest::get(server.url(path))
        .await
        .expect("the server answers");
    let status = answer.status().as_u16();
    (status, answer.json().await.unwrap_or(Value::Null))
}

async fn send(
    server: &Server,
    method: reqwest::Method,
    path: &str,
    body: Option<Value>,
) -> (u16, Value) {
    let mut request = reqwest::Client::new().request(method, server.url(path));
    if let Some(body) = body {
        request = request.json(&body);
    }
    let answer = request.send().await.expect("the server answers");
    let status = answer.status().as_u16();
    (status, answer.json().await.unwrap_or(Value::Null))
}

async fn status(server: &Server) -> Value {
    let (code, status) = get(server, "/api/tags/dictionary").await;
    assert_eq!(code, 200, "{status}");
    status
}

/// Waits until the status of the dictionary is as `until` says, and answers with it.
async fn wait(server: &Server, until: impl Fn(&Value) -> bool) -> Value {
    let deadline = Instant::now() + server::PATIENCE;
    loop {
        let status = status(server).await;
        if until(&status) {
            return status;
        }
        assert!(
            Instant::now() < deadline,
            "the dictionary did not come to it: {status}"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn post(server: &Server, path: &str) -> (u16, Value) {
    send(server, reqwest::Method::POST, path, None).await
}

/// Fetches the dictionary, and answers with its status once it is made.
async fn fetched(server: &Server) -> Value {
    let (code, started) = send(
        server,
        reqwest::Method::POST,
        "/api/tags/dictionary/fetch",
        None,
    )
    .await;
    assert_eq!(code, 202, "{started}");
    let status = wait(server, |status| status["fetch"]["state"] != "running").await;
    assert_eq!(status["fetch"]["state"], "done", "{status}");
    status
}

/// The names of the tags `typed` finds.
async fn suggested(server: &Server, typed: &str) -> Vec<String> {
    let path = format!("/api/tags/suggest?q={}", urlencode(typed));
    let (code, answer) = get(server, &path).await;
    assert_eq!(code, 200, "{answer}");
    answer["suggestions"]
        .as_array()
        .expect("the suggestions are a list")
        .iter()
        .map(|found| found["name"].as_str().expect("a name").to_owned())
        .collect()
}

fn urlencode(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-' | b'.' => {
                (byte as char).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

#[tokio::test]
async fn the_dictionary_is_fetched_as_pinned_looked_up_and_kept_from_the_restricted_while_off() {
    let home = tempfile::tempdir().unwrap();
    let (publisher, pins) = sources::publish(&home.path().join("work"));
    let server = start(home.path(), &pins, false);

    // no dictionary is no fault
    let before = status(&server).await;
    assert_eq!(before["installed"], Value::Null, "{before}");
    assert_eq!(before["current"], false);
    assert_eq!(before["sources"].as_array().map(Vec::len), Some(4));
    assert!(suggested(&server, "aka").await.is_empty());

    let done = fetched(&server).await;
    assert_eq!(done["installed"]["version"], done["latest"], "{done}");
    assert_eq!(done["current"], true);
    assert_eq!(done["installed"]["tags"], 25, "two are hidden: {done}");
    assert!(
        publisher
            .agents()
            .iter()
            .all(|agent| agent.contains("Chrome/")),
        "{:?}",
        publisher.agents()
    );

    assert_eq!(suggested(&server, "akag").await, ["red_hair"]);
    let (_, found) = get(&server, "/api/tags/suggest?q=aka&limit=1").await;
    assert_eq!(
        found["suggestions"][0],
        json!({"kind": "tag", "name": "red_hair", "type": "general", "category": "appearance",
               "slot": "appearance:hair", "posts": 700, "ja": "赤髪", "reading": "あかかみ",
               "overridden": false, "matched": "reading", "insert": "red hair"})
    );
    assert_eq!(suggested(&server, "とうだい").await, ["lighthouse"]);
    assert_eq!(suggested(&server, "light").await, ["lighthouse"]);
    assert_eq!(suggested(&server, "redhead").await, ["red_hair"]);
    assert_eq!(
        suggested(&server, "mihon").await,
        ["sample_painter"],
        "an artist is shown"
    );
    assert_eq!(suggested(&server, "見本").await, ["sample_painter"]);
    assert!(suggested(&server, "sample_r").await.is_empty());
    assert_eq!(
        suggested(&server, "unsorted").await,
        ["unsorted_view"],
        "its slot shows what no group holds; the other is of no slot"
    );

    let (_, tree) = get(&server, "/api/tags/categories").await;
    let ids: Vec<&str> = tree["categories"]
        .as_array()
        .unwrap()
        .iter()
        .map(|category| category["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["appearance", "scenery", "other"], "{tree}");
    let (_, listed) = get(&server, "/api/tags?category=pose").await;
    assert_eq!(listed["total"], 0);
    let (_, listed) = get(&server, "/api/tags?slot=other:artist").await;
    assert_eq!(listed["tags"][0]["name"], "sample_painter");
    let (code, _) = get(&server, "/api/tags/entry?name=sample_restricted").await;
    assert_eq!(code, 404);
    let (code, entry) = get(&server, "/api/tags/entry?name=red_hair").await;
    assert_eq!(
        (code, &entry["aliases"]),
        (200, &json!(["redhead", "/redh"]))
    );
    drop(server);

    let server = start(home.path(), &pins, true);
    let on = status(&server).await;
    assert_eq!(
        (
            on["installed"]["tags"].clone(),
            on["restricted_categories"].clone()
        ),
        (json!(27), json!(true))
    );
    assert_eq!(
        suggested(&server, "unsorted").await,
        ["unsorted_thing", "unsorted_view"]
    );
    assert_eq!(
        suggested(&server, "mihon").await,
        ["sample_restricted", "sample_painter"]
    );
    let (_, listed) = get(&server, "/api/tags?category=pose").await;
    assert_eq!(listed["total"], 1);
    let (code, _) = get(&server, "/api/tags/entry?name=sample_restricted").await;
    assert_eq!(code, 200);
}

#[tokio::test]
async fn a_list_of_a_slot_or_a_category_is_narrowed_by_what_is_typed() {
    let home = tempfile::tempdir().unwrap();
    let (_publisher, pins) = sources::publish(&home.path().join("work"));
    let server = start(home.path(), &pins, false);
    fetched(&server).await;
    // as a search folds it, within the slot or the category
    let names = |listed: &Value| -> Vec<String> {
        listed["tags"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tag| tag["name"].as_str().unwrap().to_owned())
            .collect()
    };
    let (_, listed) = get(&server, "/api/tags?category=appearance&q=Red%20H").await;
    assert_eq!(
        (names(&listed), &listed["total"]),
        (vec!["red_hair".to_owned()], &json!(1))
    );
    assert_eq!(
        listed["tags"][0]["insert"], "red hair",
        "written as a search writes it"
    );
    let (_, listed) = get(&server, "/api/tags?slot=scenery:setting&q=%E7%81%AF").await;
    assert_eq!(names(&listed), ["lighthouse"], "by its Japanese name");
    let (_, listed) = get(&server, "/api/tags?category=appearance&q=light").await;
    assert_eq!(listed["total"], 0, "the lighthouse is of another category");
}

#[tokio::test]
async fn a_prompt_is_read_by_the_dictionary_and_written_for_the_family_of_the_model() {
    let home = tempfile::tempdir().unwrap();
    let (_publisher, pins) = sources::publish(&home.path().join("work"));
    let server = start(home.path(), &pins, false);
    let written = "(red hair:1.2), sample painter, sample_restricted, a lighthouse (at night)";
    let preview = |model: &'static str| {
        let body = json!({"model": model, "positive": written, "negative": "blurry"});
        let server = &server;
        async move {
            let (code, read) = send(
                server,
                reqwest::Method::POST,
                "/api/prompts/preview",
                Some(body),
            )
            .await;
            assert_eq!(code, 200, "{read}");
            read
        }
    };

    // without a dictionary, brackets and weights alone are read
    let read = preview("anima-turbo-v1.2").await;
    assert!(
        read["positive"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|item| item["kind"] == "text")
    );
    fetched(&server).await;

    let read = preview("anima-turbo-v1.2").await;
    assert_eq!(
        (&read["family"], &read["weights"]),
        (&json!("anima"), &json!(true))
    );
    let items = &read["positive"]["items"];
    assert_eq!(
        items[0],
        json!({"kind": "tag", "text": "red hair", "name": "red_hair", "type": "general", "weight": 1.2, "break": false})
    );
    assert_eq!(
        (&items[1]["name"], &items[1]["type"]),
        (&json!("sample_painter"), &json!("artist"))
    );
    assert_eq!(
        items[2],
        json!({"kind": "text", "text": "sample_restricted", "weight": 1.0, "break": false}),
        "hidden"
    );
    assert_eq!(
        read["positive"]["sent"],
        r"(red hair:1.2), @sample painter, sample_restricted, a lighthouse \(at night\)"
    );
    assert_eq!(read["positive"]["weights_left_out"], false);
    assert_eq!(read["negative"]["sent"], "blurry");

    let read = preview("illustrious-xl-v2.0").await;
    assert_eq!(
        read["positive"]["sent"],
        r"(red hair:1.2), sample painter, sample_restricted, a lighthouse \(at night\)"
    );
    let read = preview("krea2-turbo").await;
    assert_eq!(read["weights"], false);
    assert_eq!(
        read["positive"]["sent"],
        "red hair, sample painter, sample_restricted, a lighthouse (at night)"
    );
    assert_eq!(read["positive"]["weights_left_out"], true);
    let read = preview("moss-image-sft").await;
    assert_eq!(
        read["positive"]["sent"],
        "red hair, @sample painter, sample_restricted, a lighthouse (at night)"
    );

    // an alias is sent as it is written, and tells the tag it is an alias of
    let body = json!({"model": "illustrious-xl-v2.0", "positive": "redhead"});
    let (code, read) = send(
        &server,
        reqwest::Method::POST,
        "/api/prompts/preview",
        Some(body),
    )
    .await;
    assert_eq!(code, 200, "{read}");
    assert_eq!(
        read["positive"]["items"][0],
        json!({"kind": "text", "text": "redhead", "alias_of": "red_hair", "weight": 1.0, "break": false})
    );
    assert_eq!(read["positive"]["sent"], "redhead");

    let (code, refused) = send(
        &server,
        reqwest::Method::POST,
        "/api/prompts/preview",
        Some(json!({"model": "missing", "positive": "x"})),
    )
    .await;
    assert_eq!(code, 400, "{refused}");
}

#[tokio::test]
async fn a_prompt_set_is_kept_and_found_before_the_tags_with_or_without_a_dictionary() {
    let home = tempfile::tempdir().unwrap();
    let (_publisher, pins) = sources::publish(&home.path().join("work"));
    let server = start(home.path(), &pins, false);
    let create = |body: Value| send(&server, reqwest::Method::POST, "/api/sets", Some(body));
    let (code, made) = create(
        json!({"label": "Red scene", "reading": "あかいばめん", "body": "red hair, (sunset:1.2)"}),
    )
    .await;
    assert_eq!(code, 201, "{made}");
    assert_eq!(made["reading"], "あかいばめん");
    let (code, _) = create(json!({"label": "red  SCENE", "body": "sky"})).await;
    assert_eq!(code, 409, "the same label");
    let (code, refused) = create(json!({"label": "Sky", "body": " , "})).await;
    assert_eq!(code, 400, "{refused}");

    // no dictionary yet: the sets alone
    let (_, found) = get(&server, "/api/tags/suggest?q=akai").await;
    assert_eq!(
        found["suggestions"],
        json!([{"kind": "set", "id": made["id"], "label": "Red scene", "reading": "あかいばめん",
                "matched": "reading", "insert": "red hair, (sunset:1.2)"}])
    );

    fetched(&server).await;
    let kinds = |found: &Value| -> Vec<(String, String)> {
        found["suggestions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|candidate| {
                let name = candidate["label"]
                    .as_str()
                    .or(candidate["name"].as_str())
                    .unwrap();
                (
                    candidate["kind"].as_str().unwrap().to_owned(),
                    name.to_owned(),
                )
            })
            .collect()
    };
    let (_, found) = get(&server, "/api/tags/suggest?q=red").await;
    assert_eq!(
        kinds(&found),
        [
            ("set".to_owned(), "Red scene".to_owned()),
            ("tag".to_owned(), "red_hair".to_owned())
        ]
    );
    let (_, found) = get(&server, "/api/tags/suggest?q=red&limit=1").await;
    assert_eq!(kinds(&found).len(), 2, "the set pushes out no tag");
    // a tag named as typed comes before the sets
    let (code, other) = create(json!({"label": "Red hair and sky", "body": "red hair, sky"})).await;
    assert_eq!(code, 201, "{other}");
    let (_, found) = get(&server, "/api/tags/suggest?q=red%20hair").await;
    assert_eq!(
        kinds(&found)[..2],
        [
            ("tag".to_owned(), "red_hair".to_owned()),
            ("set".to_owned(), "Red hair and sky".to_owned())
        ]
    );
    let path = format!("/api/sets/{}", other["id"]);
    let (code, _) = send(&server, reqwest::Method::DELETE, &path, None).await;
    assert_eq!(code, 204);

    let id = made["id"].as_i64().unwrap();
    let (code, changed) = send(
        &server,
        reqwest::Method::PUT,
        &format!("/api/sets/{id}"),
        Some(json!({"label": "Evening", "body": "sunset"})),
    )
    .await;
    assert_eq!((code, &changed["label"]), (200, &json!("Evening")));
    let (_, listed) = get(&server, "/api/sets").await;
    assert_eq!(listed["sets"].as_array().map(Vec::len), Some(1));
    let (_, found) = get(&server, "/api/tags/suggest?q=red").await;
    assert_eq!(kinds(&found), [("tag".to_owned(), "red_hair".to_owned())]);
    let gone = send(
        &server,
        reqwest::Method::DELETE,
        &format!("/api/sets/{id}"),
        None,
    )
    .await;
    assert_eq!(gone.0, 204);
    let again = send(
        &server,
        reqwest::Method::DELETE,
        &format!("/api/sets/{id}"),
        None,
    )
    .await;
    assert_eq!(again.0, 404);
}

#[tokio::test]
async fn the_users_overrides_win_and_outlast_the_next_fetch() {
    let home = tempfile::tempdir().unwrap();
    let (_publisher, pins) = sources::publish(&home.path().join("work"));
    let server = start(home.path(), &pins, false);
    fetched(&server).await;

    let put = |body: Value| {
        send(
            &server,
            reqwest::Method::PUT,
            "/api/tags/overrides",
            Some(body),
        )
    };
    let (code, lighthouse) = put(json!({"name": "lighthouse", "ja": "ライトハウス"})).await;
    assert_eq!(code, 200, "{lighthouse}");
    assert_eq!(lighthouse["reading"], "らいとはうす");
    assert_eq!(lighthouse["dictionary"]["ja"], "灯台");
    let (code, own) = put(json!({"name": "my_lantern", "ja": "手提げ灯", "reading": "てさげとう", "slot": "scenery:props"})).await;
    assert_eq!((code, own["type"].clone()), (200, json!("custom")), "{own}");
    let (code, _) = put(json!({"name": "sample_restricted", "ja": "見本の語"})).await;
    assert_eq!(code, 404, "a hidden tag takes no override");
    let (code, refused) = put(json!({"name": "lighthouse", "reading": "raito"})).await;
    assert_eq!(code, 400, "{refused}");
    assert!(
        refused["error"].as_str().unwrap().contains("reading"),
        "{refused}"
    );

    assert_eq!(suggested(&server, "raito").await, ["lighthouse"]);
    assert!(suggested(&server, "toudai").await.is_empty());
    assert_eq!(suggested(&server, "tesage").await, ["my_lantern"]);

    fetched(&server).await;
    assert_eq!(
        suggested(&server, "raito").await,
        ["lighthouse"],
        "the override outlasts the fetch"
    );
    let (_, overrides) = get(&server, "/api/tags/overrides").await;
    let names: Vec<&str> = overrides["overrides"]
        .as_array()
        .unwrap()
        .iter()
        .map(|own| own["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["my_lantern", "lighthouse"]);

    let delete = "/api/tags/overrides?name=lighthouse";
    let deleted = send(&server, reqwest::Method::DELETE, delete, None).await;
    assert_eq!(deleted.0, 204);
    assert_eq!(suggested(&server, "toudai").await, ["lighthouse"]);
    let again = send(&server, reqwest::Method::DELETE, delete, None).await;
    assert_eq!(again.0, 404);

    // without the dictionary, the user's own words alone
    let removed = send(
        &server,
        reqwest::Method::DELETE,
        "/api/tags/dictionary",
        None,
    )
    .await;
    assert_eq!(removed.0, 204);
    assert_eq!(status(&server).await["installed"], Value::Null);
    assert!(!home.path().join("state/image-desk/tags.sqlite3").exists());
    assert_eq!(suggested(&server, "tesage").await, ["my_lantern"]);
    assert!(suggested(&server, "akag").await.is_empty());
}

#[tokio::test]
async fn a_fetch_stopped_failed_or_cut_off_leaves_the_dictionary_in_use() {
    let home = tempfile::tempdir().unwrap();
    let (publisher, pins) = sources::publish(&home.path().join("work"));
    let server = start(home.path(), &pins, false);
    let built = fetched(&server).await["installed"]["built"].clone();
    let groups = sources::groups().into_bytes();
    publisher.set("/groups.json", Route::Held(groups));
    let at_groups = |status: &Value| {
        status["fetch"]["source"] == "groups" && status["fetch"]["done"].as_u64() > Some(0)
    };
    let finished = |status: &Value| status["fetch"]["state"] != "running";

    // stopped while a source comes
    post(&server, "/api/tags/dictionary/fetch").await;
    wait(&server, at_groups).await;
    let (code, _) = post(&server, "/api/tags/dictionary/fetch").await;
    assert_eq!(code, 409, "one fetch at a time");
    let (code, _) = send(
        &server,
        reqwest::Method::DELETE,
        "/api/tags/dictionary",
        None,
    )
    .await;
    assert_eq!(code, 409, "nor is the dictionary removed while one runs");
    assert_eq!(post(&server, "/api/tags/dictionary/cancel").await.0, 200);
    let stopped = wait(&server, finished).await;
    assert_eq!(stopped["fetch"]["state"], "stopped", "{stopped}");
    assert_eq!(stopped["installed"]["built"], built);
    assert_eq!(suggested(&server, "akag").await, ["red_hair"]);

    // cut off by the end of the desk
    post(&server, "/api/tags/dictionary/fetch").await;
    wait(&server, at_groups).await;
    drop(server);
    let server = start(home.path(), &pins, false);
    let after = status(&server).await;
    assert_eq!(after["installed"]["built"], built, "{after}");
    assert_eq!(after["fetch"]["state"], "idle");
    assert_eq!(suggested(&server, "akag").await, ["red_hair"]);
    let state = home.path().join("state/image-desk");
    assert!(!state.join("tags.sqlite3.part").exists());

    // a source not yet fetched that is not the one pinned
    publisher.release();
    let readings = publisher.body("/ipadic.zip");
    publisher.set("/ipadic.zip", Route::Body(vec![0; readings.len()]));
    post(&server, "/api/tags/dictionary/fetch").await;
    let failed = wait(&server, finished).await;
    assert_eq!(failed["fetch"]["state"], "failed", "{failed}");
    let error = failed["fetch"]["error"].as_str().unwrap_or_default();
    assert!(
        error.contains("readings") && error.contains("SHA-256"),
        "{failed}"
    );
    assert_eq!(failed["installed"]["built"], built);

    // and again once it is
    publisher.set("/ipadic.zip", Route::Body(readings));
    let again = fetched(&server).await;
    assert_ne!(again["installed"]["built"], built);
    assert!(
        !state.join("tags-fetch").exists(),
        "what was fetched is let go"
    );
}

#[tokio::test]
async fn a_request_of_the_wrong_form_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let server = Server::start(home.path(), |_| {});
    for path in [
        "/api/tags/suggest",
        "/api/tags/suggest?q=a&other=1",
        "/api/tags",
        "/api/tags?slot=a:b&category=a",
        "/api/tags/entry",
    ] {
        let (code, answer) = get(&server, path).await;
        assert_eq!(code, 400, "{path}: {answer}");
        assert!(answer["error"].is_string(), "{path}: {answer}");
    }
    let (code, _) = send(
        &server,
        reqwest::Method::PUT,
        "/api/tags/overrides",
        Some(json!({"ja": "猫"})),
    )
    .await;
    assert_eq!(code, 400, "a name is needed");
    let (code, _) = get(&server, "/api/tags/entry?name=missing").await;
    assert_eq!(code, 404);
}

#[tokio::test]
async fn brackets_as_deep_as_a_prompt_can_be_are_read_at_once_and_a_longer_prompt_is_refused() {
    let home = tempfile::tempdir().unwrap();
    let (_publisher, pins) = sources::publish(&home.path().join("work"));
    let server = start(home.path(), &pins, false);
    // brackets as deep as a prompt can be, or left open, are read at once; a longer prompt is
    // refused by its name
    let deepest = format!("{}a{}", "(".repeat(9_999), ")".repeat(9_999));
    for (positive, code) in [
        (deepest, 200),
        ("(".repeat(20_000), 200),
        (
            format!("{}a{}", "(".repeat(20_000), ")".repeat(20_000)),
            400,
        ),
        ("(".repeat(80_000), 400),
    ] {
        let begun = Instant::now();
        let (got, read) = send(
            &server,
            reqwest::Method::POST,
            "/api/prompts/preview",
            Some(json!({"model": "illustrious-xl-v2.0", "positive": positive})),
        )
        .await;
        assert_eq!(got, code, "{read}");
        assert!(
            begun.elapsed() < Duration::from_secs(5),
            "{:?}",
            begun.elapsed()
        );
    }
    let (code, _) = get(&server, "/api/info").await;
    assert_eq!(code, 200, "the desk goes on");
}

#[tokio::test]
async fn prompt_sets_support_categories_filtering_and_idempotent_preset_seeding() {
    let home = tempfile::tempdir().unwrap();
    let server = Server::start(home.path(), |_| {});

    // Omitting category defaults to "other" for backward compatibility.
    let (code, other) = send(
        &server,
        reqwest::Method::POST,
        "/api/sets",
        Some(json!({"label": "Legacy", "body": "sky, cloud"})),
    )
    .await;
    assert_eq!(code, 201, "{other}");
    assert_eq!(other["category"], "other");

    // Explicit category on create and update.
    let (code, comp) = send(
        &server,
        reqwest::Method::POST,
        "/api/sets",
        Some(json!({"label": "My Angle", "body": "from below", "category": "composition"})),
    )
    .await;
    assert_eq!(code, 201, "{comp}");
    assert_eq!(comp["category"], "composition");
    let id = comp["id"].as_i64().unwrap();

    let (code, updated) = send(
        &server,
        reqwest::Method::PUT,
        &format!("/api/sets/{id}"),
        Some(json!({"label": "My Angle", "body": "from below", "category": "pose"})),
    )
    .await;
    assert_eq!(code, 200, "{updated}");
    assert_eq!(updated["category"], "pose");

    // Invalid category on create and query returns 400.
    let (code, _) = send(
        &server,
        reqwest::Method::POST,
        "/api/sets",
        Some(json!({"label": "Bad", "body": "sky", "category": "bogus"})),
    )
    .await;
    assert_eq!(code, 400);

    let (code, _) = get(&server, "/api/sets?category=bogus").await;
    assert_eq!(code, 400);

    // Filter by category.
    let (code, poses) = get(&server, "/api/sets?category=pose").await;
    assert_eq!(code, 200, "{poses}");
    assert_eq!(poses["sets"].as_array().unwrap().len(), 1);
    assert_eq!(poses["sets"][0]["label"], "My Angle");

    // Seeding built-in presets is idempotent.
    let (code, first) = post(&server, "/api/sets/seed").await;
    assert_eq!(code, 200, "{first}");
    let added = first["added"].as_u64().unwrap();
    assert!(added >= 15, "{first}");
    assert_eq!(first["skipped"], 0);

    let (code, second) = post(&server, "/api/sets/seed").await;
    assert_eq!(code, 200, "{second}");
    assert_eq!(second["added"], 0);
    assert_eq!(second["skipped"], added);
}
