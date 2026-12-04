//! The inbox of the binary: pictures another tool hands in, which wait there until the user
//! takes them onto the shelf (and into the album) or throws them away, and what is refused.
use serde_json::{Value, json};

use server::Server;

#[path = "support/server.rs"]
mod server;

/// A PNG of `width` by `height` of one colour.
fn png(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("a header");
    let pixels: Vec<u8> = (0..width * height).flat_map(|_| [40, 90, 160]).collect();
    writer.write_image_data(&pixels).expect("the pixels");
    writer.finish().expect("a whole PNG");
    out
}

/// The binary at home in a directory of its own, with no ComfyUI to draw with: what the album
/// holds is brought.
struct Rig {
    _home: tempfile::TempDir,
    server: Server,
    http: reqwest::Client,
}

impl Rig {
    fn start() -> Self {
        let home = tempfile::tempdir().expect("a home for the binary");
        let settings = home.path().join("config.yaml");
        std::fs::write(&settings, "comfyui: http://127.0.0.1:9\n").expect("the settings");
        let server = Server::start(home.path(), |command| {
            command.arg("--config").arg(&settings);
        });
        Self {
            _home: home,
            server,
            http: reqwest::Client::new(),
        }
    }

    async fn answer(&self, request: reqwest::RequestBuilder) -> (u16, Value) {
        let answer = request.send().await.expect("the binary answers");
        let status = answer.status().as_u16();
        let text = answer.text().await.expect("a body");
        let body = if text.is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&text).unwrap_or_else(|_| panic!("JSON: {text}"))
        };
        (status, body)
    }

    async fn get(&self, path: &str) -> (u16, Value) {
        self.answer(self.http.get(self.server.url(path))).await
    }

    async fn post(&self, path: &str, body: &Value) -> (u16, Value) {
        self.answer(self.http.post(self.server.url(path)).json(body))
            .await
    }

    async fn delete(&self, path: &str) -> (u16, Value) {
        self.answer(self.http.delete(self.server.url(path))).await
    }

    /// Hands `bytes` in as `kind`, with the query `query`.
    async fn hand_in(&self, query: &str, bytes: Vec<u8>, kind: &str) -> (u16, Value) {
        let url = self.server.url(&format!("/api/inbox?{query}"));
        self.answer(self.http.post(url).header("content-type", kind).body(bytes))
            .await
    }

    /// Hands a picture in from `sender`, and answers with its id.
    async fn handed(&self, sender: &str) -> Value {
        let (status, item) = self
            .hand_in(
                &format!("sender={sender}&note=make%20it%20evening"),
                png(48, 32),
                "image/png",
            )
            .await;
        assert_eq!(status, 201, "{item}");
        item["id"].clone()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_picture_handed_in_waits_until_it_is_taken_onto_the_shelf_or_thrown_away() {
    let rig = Rig::start();
    let (status, item) = rig
        .hand_in(
            "sender=video-desk&note=%E5%A4%95%E6%96%B9%E3%81%AB%E3%81%97%E3%81%A6&source=shot%203%2C%20frame%20120&name=frame.png",
            png(48, 32),
            "image/png",
        )
        .await;
    assert_eq!(status, 201, "{item}");
    assert_eq!(
        (
            &item["sender"],
            &item["note"],
            &item["source"],
            &item["width"]
        ),
        (
            &json!("video-desk"),
            &json!("夕方にして"),
            &json!("shot 3, frame 120"),
            &json!(48)
        )
    );
    let id = item["id"].clone();
    let (_, inbox) = rig.get("/api/inbox").await;
    assert_eq!(
        (&inbox["count"], &inbox["items"][0]["id"]),
        (&json!(1), &id)
    );
    let (_, queue) = rig.get("/api/queue").await;
    assert_eq!(queue["inbox"], 1, "the page is told how many wait");
    for (path, kind) in [("small", "image/webp"), ("picture", "image/png")] {
        let answer = rig
            .http
            .get(rig.server.url(&format!("/api/inbox/{id}/{path}")))
            .send()
            .await
            .unwrap();
        assert_eq!(answer.status().as_u16(), 200);
        assert_eq!(answer.headers()["content-type"], kind);
    }
    let (_, shelf) = rig.get("/api/finals").await;
    assert_eq!(shelf["finals"], json!([]), "not on the shelf yet");

    // taken in, with a label: onto the shelf, into the album, out of the inbox
    let (_, label) = rig.post("/api/labels", &json!({"name": "evening"})).await;
    let (status, refused) = rig
        .post(
            &format!("/api/inbox/{id}/take"),
            &json!({"labels": [987_654]}),
        )
        .await;
    assert_eq!(status, 404, "{refused}");
    let (status, taken) = rig
        .post(
            &format!("/api/inbox/{id}/take"),
            &json!({"labels": [label["id"]]}),
        )
        .await;
    assert_eq!(status, 201, "{taken}");
    assert_eq!(
        (&taken["kind"], &taken["name"]),
        (&json!("import"), &json!("frame.png"))
    );
    let (_, album) = rig.get(&format!("/api/album?labels={}", label["id"])).await;
    assert_eq!(album["pictures"][0]["id"], taken["id"]);
    let (status, _) = rig.get(&format!("/api/inbox/{id}")).await;
    assert_eq!(status, 404);
    let (_, queue) = rig.get("/api/queue").await;
    assert_eq!(queue["inbox"], 0);

    // taken in alone, it is on the shelf and not in the album; thrown away, it is gone
    let alone = rig.handed("renderer").await;
    let (status, taken) = rig
        .post(&format!("/api/inbox/{alone}/take"), &json!({}))
        .await;
    assert_eq!(status, 201, "{taken}");
    assert_eq!(taken["name"], "renderer", "named by who sent it");
    let (status, _) = rig.get(&format!("/api/album/{}", taken["id"])).await;
    assert_eq!(status, 404);
    let away = rig.handed("renderer").await;
    let (status, _) = rig.delete(&format!("/api/inbox/{away}")).await;
    assert_eq!(status, 204);
    let (_, inbox) = rig.get("/api/inbox").await;
    assert_eq!(inbox["count"], 0);
    let (status, _) = rig.delete(&format!("/api/inbox/{away}")).await;
    assert_eq!(status, 404);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_cannot_be_handed_in_is_refused_with_why() {
    let rig = Rig::start();
    for (query, bytes, kind, status) in [
        ("note=a", png(8, 8), "image/png", 400),
        ("sender=a", png(8, 8), "image/png", 400),
        ("sender=%20&note=a", png(8, 8), "image/png", 400),
        ("sender=a&note=b", png(8, 8), "text/plain", 415),
        (
            "sender=a&note=b",
            b"GIF89a not a picture".to_vec(),
            "image/gif",
            400,
        ),
        (
            "sender=a&note=b",
            png(8, 8)[..40].to_vec(),
            "image/png",
            400,
        ),
    ] {
        let (answered, told) = rig.hand_in(query, bytes, kind).await;
        assert_eq!(answered, status, "{query} {kind}: {told}");
        assert!(told["error"].is_string(), "{told}");
    }
    // told by the field, as every refusal is
    for (query, told) in [
        ("note=a", "sender: it is missing"),
        ("sender=a", "note: it is missing"),
        (
            "sender=a&note=b&from=c",
            "from: there is no such field (the fields are sender, note, source, name)",
        ),
    ] {
        let (_, answer) = rig.hand_in(query, png(8, 8), "image/png").await;
        assert_eq!(answer["error"], told, "{query}");
    }
    // a page of another site cannot hand one in
    let refused = rig
        .http
        .post(rig.server.url("/api/inbox?sender=a&note=b"))
        .header("content-type", "image/png")
        .header("origin", "https://elsewhere.example")
        .body(png(8, 8))
        .send()
        .await
        .unwrap();
    assert_eq!(refused.status().as_u16(), 403);
    // as many as it takes, and no more
    for _ in 0..100 {
        rig.handed("a").await;
    }
    let (status, told) = rig.hand_in("sender=a&note=b", png(8, 8), "image/png").await;
    assert_eq!(status, 409, "{told}");
    assert!(told["error"].as_str().unwrap().contains("100"), "{told}");
}
