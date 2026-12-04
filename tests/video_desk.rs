//! Handing pictures of the shelf on to video-desk, by a stand-in for it: its labels told by id
//! and name alone, pictures sent one after another as their whole PNG under a label, each
//! told how it went, a character's pictures before those named, and video-desk away or
//! refusing told short while the desk goes on. Without an address, nothing is handed on.
use axum::{
    Json, Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::get,
};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    path::Path,
    sync::{Arc, Mutex},
};
use tokio::{net::TcpListener, task::JoinHandle};

use server::Server;

#[path = "support/server.rs"]
mod server;

/// What the stand-in tells when it fails, which the desk is not to pass on.
const INSIDE: &str = "/srv/video-desk/state/assets is full";

/// A file of a form the stand-in heard.
#[derive(Debug, Clone)]
struct Upload {
    label: Option<String>,
    field: String,
    file_name: String,
    kind: String,
    bytes: Vec<u8>,
}

#[derive(Default)]
struct Stand {
    /// It answers every request with an error page.
    broken: bool,
    /// How many uploads to come it refuses.
    refusing: usize,
    /// Its assets: each id with its labels.
    assets: BTreeMap<String, Vec<String>>,
    heard: Vec<Upload>,
}

type Shared = Arc<Mutex<Stand>>;

struct VideoDesk {
    base: String,
    stand: Shared,
    task: JoinHandle<()>,
}

impl VideoDesk {
    async fn start() -> Self {
        let stand = Shared::default();
        let app = Router::new()
            .route("/api/labels", get(labels))
            .route("/api/assets", get(assets).post(upload))
            .with_state(stand.clone());
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
        let address = listener.local_addr().expect("an address");
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });
        Self {
            base: format!("http://{address}"),
            stand,
            task,
        }
    }

    fn stand(&self) -> std::sync::MutexGuard<'_, Stand> {
        self.stand.lock().expect("the stand-in")
    }
}

/// The id video-desk gives a picture: the first 8 bytes of its SHA-256, in hex.
fn id_of(bytes: &[u8]) -> String {
    Sha256::digest(bytes)[..8]
        .iter()
        .fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

fn broken() -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        format!("<html><body>{INSIDE}</body></html>"),
    )
        .into_response()
}

async fn labels(State(stand): State<Shared>) -> Response {
    if stand.lock().expect("the stand-in").broken {
        return broken();
    }
    Json(json!({"labels": [
        {"id": "l1", "name": "Sea", "jobs": 2, "videos": 1},
        {"id": "l2", "name": "Town", "jobs": 0, "videos": 0}
    ]}))
    .into_response()
}

async fn assets(State(stand): State<Shared>) -> Response {
    let stand = stand.lock().expect("the stand-in");
    if stand.broken {
        return broken();
    }
    let assets: Vec<Value> = stand
        .assets
        .iter()
        .map(|(id, labels)| json!({"id": id, "labels": labels}))
        .collect();
    Json(json!({"assets": assets})).into_response()
}

/// The parts of a `multipart/form-data` body: each its headers and its bytes.
fn parts(headers: &HeaderMap, body: &[u8]) -> Vec<(String, Vec<u8>)> {
    let kind = headers["content-type"].to_str().expect("a content type");
    let boundary = kind
        .split("boundary=")
        .nth(1)
        .expect("a boundary")
        .to_owned();
    let marker = format!("--{boundary}").into_bytes();
    let mut found = Vec::new();
    let mut rest = body;
    while let Some(at) = rest
        .windows(marker.len())
        .position(|w| w == marker.as_slice())
    {
        let part = &rest[..at];
        rest = &rest[at + marker.len()..];
        let Some(part) = part.strip_suffix(b"\r\n") else {
            continue;
        };
        let part = part.strip_prefix(b"\r\n").unwrap_or(part);
        let split = part
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .expect("headers end");
        found.push((
            String::from_utf8(part[..split].to_vec()).expect("text headers"),
            part[split + 4..].to_vec(),
        ));
    }
    found
}

/// The value of `key="…"` in `headers`.
fn quoted(headers: &str, key: &str) -> Option<String> {
    let start = headers.find(&format!("{key}=\""))? + key.len() + 2;
    let end = headers[start..].find('"')? + start;
    Some(headers[start..end].to_owned())
}

async fn upload(State(stand): State<Shared>, headers: HeaderMap, body: Bytes) -> Response {
    let mut stand = stand.lock().expect("the stand-in");
    if stand.broken {
        return broken();
    }
    let mut label = None;
    let mut file = None;
    for (head, bytes) in parts(&headers, &body) {
        let field = quoted(&head, "name").expect("a field name");
        match quoted(&head, "filename") {
            Some(file_name) => {
                let kind = head
                    .lines()
                    .find_map(|line| line.strip_prefix("Content-Type: "))
                    .unwrap_or_default()
                    .to_owned();
                file = Some((field, file_name, kind, bytes));
            }
            None if field == "label" => {
                label = Some(String::from_utf8(bytes).expect("a text label"));
            }
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(
                        json!({"error": "invalid", "message": format!("unknown field {field:?}")}),
                    ),
                )
                    .into_response();
            }
        }
    }
    let (field, file_name, kind, bytes) = file.expect("a file");
    stand.heard.push(Upload {
        label: label.clone(),
        field,
        file_name,
        kind,
        bytes: bytes.clone(),
    });
    if stand.refusing > 0 {
        stand.refusing -= 1;
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"error": "storage", "message": INSIDE})),
        )
            .into_response();
    }
    if label
        .as_deref()
        .is_some_and(|label| !["l1", "l2"].contains(&label))
    {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error": "no_such_label", "message": "no such label"})),
        )
            .into_response();
    }
    let id = id_of(&bytes);
    let labels = stand.assets.entry(id.clone()).or_default();
    if let Some(label) = label
        && !labels.contains(&label)
    {
        labels.push(label);
    }
    let labels = labels.clone();
    (
        StatusCode::CREATED,
        Json(
            json!({"id": id, "file": format!("{id}.png"), "name": "x", "width": 8,
                    "height": 8, "labels": labels, "created_unix": 1}),
        ),
    )
        .into_response()
}

/// The binary at home in `home`, handing pictures on to the video-desk at `address`, if any.
fn desk(home: &Path, address: Option<&str>) -> Server {
    let settings = home.join("config.yaml");
    std::fs::write(&settings, "comfyui: http://127.0.0.1:9\n").expect("the settings");
    Server::start(home, |command| {
        command.arg("--config").arg(&settings);
        if let Some(address) = address {
            command.env("IMAGE_DESK_VIDEO_DESK", address);
        }
    })
}

/// A PNG of `width` by `height` of one colour, `shade`.
fn png(width: u32, height: u32, shade: u8) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("a header");
    let pixels: Vec<u8> = (0..width * height).flat_map(|_| [shade, 90, 160]).collect();
    writer.write_image_data(&pixels).expect("the pixels");
    writer.finish().expect("a whole PNG");
    out
}

struct Asker {
    http: reqwest::Client,
    server: Server,
}

impl Asker {
    async fn answer(&self, request: reqwest::RequestBuilder) -> (u16, Value) {
        let answer = request.send().await.expect("the binary answers");
        let status = answer.status().as_u16();
        (status, answer.json().await.unwrap_or(Value::Null))
    }

    async fn get(&self, path: &str) -> (u16, Value) {
        self.answer(self.http.get(self.server.url(path))).await
    }

    async fn post(&self, path: &str, body: &Value) -> (u16, Value) {
        self.answer(self.http.post(self.server.url(path)).json(body))
            .await
    }

    /// Brings a PNG onto the shelf, and answers with its id.
    async fn import(&self, bytes: Vec<u8>) -> i64 {
        let url = self.server.url("/api/imports?name=sample.png");
        let request = self.http.post(url).header("content-type", "image/png");
        let (status, imported) = self.answer(request.body(bytes)).await;
        assert_eq!(status, 201, "{imported}");
        imported["id"].as_i64().expect("an id")
    }

    /// The whole picture of `id`, as the desk keeps it.
    async fn whole(&self, id: i64) -> Vec<u8> {
        let url = self.server.url(&format!("/api/finals/{id}/picture"));
        let answer = self.http.get(url).send().await.expect("an answer");
        assert_eq!(answer.status().as_u16(), 200, "the picture of {id}");
        answer.bytes().await.expect("the bytes").to_vec()
    }

    async fn send(&self, body: Value) -> (u16, Value) {
        self.post("/api/video-desk/send", &body).await
    }
}

fn asker(server: Server) -> Asker {
    Asker {
        http: reqwest::Client::new(),
        server,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pictures_are_handed_on_under_a_label_one_after_another_each_told_how_it_went() {
    let video = VideoDesk::start().await;
    let home = tempfile::tempdir().unwrap();
    let desk = asker(desk(home.path(), Some(&format!("{}/", video.base))));
    let (_, info) = desk.get("/api/info").await;
    assert_eq!(info["video_desk"], true, "{info}");

    let (status, labels) = desk.get("/api/video-desk/labels").await;
    assert_eq!(status, 200, "{labels}");
    assert_eq!(
        labels,
        json!({"labels": [{"id": "l1", "name": "Sea"}, {"id": "l2", "name": "Town"}]}),
        "their ids and names alone"
    );

    let one = desk.import(png(8, 8, 10)).await;
    let two = desk.import(png(8, 6, 20)).await;
    let three = desk.import(png(6, 8, 30)).await;
    let (status, sent) = desk.send(json!({"label": "l1", "pictures": [one]})).await;
    assert_eq!(status, 200, "{sent}");
    let whole = desk.whole(one).await;
    assert_eq!(
        sent,
        json!({"label": "l1", "sent": [{"picture": one, "asset": id_of(&whole), "existed": false}]})
    );
    let heard = video.stand().heard[0].clone();
    assert_eq!(heard.bytes, whole, "the whole PNG, as it is kept");
    assert_eq!(heard.label.as_deref(), Some("l1"));
    assert_eq!(
        (heard.field.as_str(), heard.kind.as_str()),
        ("file", "image/png")
    );
    assert_eq!(heard.file_name, format!("image-desk-{one}.png"));

    // the same picture again is the asset video-desk has, under the other label as well
    let (status, sent) = desk
        .send(json!({"label": "l2", "pictures": [one, two, one]}))
        .await;
    assert_eq!(status, 200, "{sent}");
    let told = sent["sent"].as_array().unwrap();
    assert_eq!(told.len(), 2, "each picture once: {sent}");
    assert_eq!(
        (told[0]["picture"].as_i64(), told[0]["existed"].as_bool()),
        (Some(one), Some(true))
    );
    assert_eq!(told[0]["asset"], id_of(&whole));
    assert_eq!(
        (told[1]["picture"].as_i64(), told[1]["existed"].as_bool()),
        (Some(two), Some(false))
    );
    assert_eq!(video.stand().assets.len(), 2, "kept once by what it holds");
    assert_eq!(video.stand().assets[&id_of(&whole)], ["l1", "l2"]);

    // one that fails leaves the others to go on, in their order
    video.stand().refusing = 1;
    let (status, sent) = desk
        .send(json!({"label": "l1", "pictures": [three, 999_999, two]}))
        .await;
    assert_eq!(status, 200, "{sent}");
    let told = sent["sent"].as_array().unwrap();
    let pictures: Vec<i64> = told
        .iter()
        .map(|one| one["picture"].as_i64().unwrap())
        .collect();
    assert_eq!(pictures, [three, 999_999, two]);
    assert_eq!(
        told[0],
        json!({"picture": three, "existed": false, "error": "video-desk answered HTTP 500 (storage)"})
    );
    assert!(
        told[1]["error"].as_str().unwrap().contains("999999"),
        "{sent}"
    );
    assert!(told[1].get("asset").is_none());
    assert_eq!(told[2]["existed"], true, "{sent}");
    assert!(!sent.to_string().contains(INSIDE), "told short: {sent}");

    // a character's pictures go first, in their order
    let character = json!({"name": "Sample One", "pictures": [{"id": three}, {"id": two}]});
    let (status, made) = desk.post("/api/characters", &character).await;
    assert_eq!(status, 201, "{made}");
    let (status, sent) = desk
        .send(json!({"label": "l2", "character": made["id"], "pictures": [one, two]}))
        .await;
    assert_eq!(status, 200, "{sent}");
    let pictures: Vec<i64> = sent["sent"]
        .as_array()
        .unwrap()
        .iter()
        .map(|one| one["picture"].as_i64().unwrap())
        .collect();
    assert_eq!(pictures, [three, two, one]);
    assert!(
        sent["sent"]
            .as_array()
            .unwrap()
            .iter()
            .all(|one| one.get("error").is_none()),
        "{sent}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_cannot_be_sent_at_all_is_refused_before_anything_is() {
    let video = VideoDesk::start().await;
    let home = tempfile::tempdir().unwrap();
    let desk = asker(desk(home.path(), Some(&video.base)));
    let one = desk.import(png(8, 8, 10)).await;
    let before = video.stand().heard.len();
    for (body, status) in [
        (json!({"label": "l9", "pictures": [one]}), 400),
        (json!({"label": "l1", "pictures": []}), 400),
        (json!({"label": "l1", "character": 999_999}), 404),
        (json!({"pictures": [one]}), 400),
    ] {
        let (got, told) = desk.send(body.clone()).await;
        assert_eq!(got, status, "{body}: {told}");
        assert!(told["error"].is_string(), "{body}: {told}");
    }
    assert_eq!(video.stand().heard.len(), before, "nothing was sent");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn video_desk_refusing_or_away_is_told_short_and_the_desk_goes_on() {
    let video = VideoDesk::start().await;
    let home = tempfile::tempdir().unwrap();
    let desk = asker(desk(home.path(), Some(&video.base)));
    let one = desk.import(png(8, 8, 10)).await;

    video.stand().broken = true;
    for (status, told) in [
        desk.get("/api/video-desk/labels").await,
        desk.send(json!({"label": "l1", "pictures": [one]})).await,
    ] {
        assert_eq!(status, 502, "{told}");
        assert_eq!(told["error"], "video-desk answered HTTP 500", "{told}");
    }

    video.task.abort();
    let _ = video.task.await;
    for (status, told) in [
        desk.get("/api/video-desk/labels").await,
        desk.send(json!({"label": "l1", "pictures": [one]})).await,
    ] {
        assert_eq!(status, 502, "{told}");
        assert_eq!(told["error"], "video-desk cannot be reached", "{told}");
    }
    let (status, shelf) = desk.get("/api/finals").await;
    assert_eq!(status, 200, "the desk goes on: {shelf}");
    assert!(!desk.whole(one).await.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_an_address_nothing_is_handed_on() {
    let home = tempfile::tempdir().unwrap();
    let desk = asker(desk(home.path(), None));
    let (_, info) = desk.get("/api/info").await;
    assert_eq!(info["video_desk"], false, "{info}");
    let one = desk.import(png(8, 8, 10)).await;
    for (status, told) in [
        desk.get("/api/video-desk/labels").await,
        desk.send(json!({"label": "l1", "pictures": [one]})).await,
    ] {
        assert_eq!(status, 409, "{told}");
        assert!(
            told["error"]
                .as_str()
                .unwrap()
                .contains("IMAGE_DESK_VIDEO_DESK"),
            "{told}"
        );
    }
}
