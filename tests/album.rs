//! The album of the binary and its labels: pictures put in and taken out, labels named, put on
//! and taken off, the album told a page at a time by its labels and kinds, and a picture of the
//! album, or one anything else keeps, not deleted, told why in one way.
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
        let sum = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        std::fs::write(
            home.path().join("catalog.yaml"),
            format!(
                "\
files:
  diffusion_models/p-image.safetensors:
    url: https://example.com/p-image.safetensors
    sha256: {sum}
    size: 100
    role: model
  text_encoders/p-te.safetensors:
    url: https://example.com/p-te.safetensors
    sha256: {sum}
    size: 100
    role: text_encoder
  vae/p-vae.safetensors:
    url: https://example.com/p-vae.safetensors
    sha256: {sum}
    size: 100
    role: vae
models:
  - id: p-image-oss
    family: p-h3-image
    name: P-Image-OSS
    files:
      - path: diffusion_models/p-image.safetensors
      - path: text_encoders/p-te.safetensors
      - path: vae/p-vae.safetensors
    recommended: {{width: 1024, height: 1024, steps: 10, cfg: 1, sampler: euler, scheduler: simple}}
    sigmas: [1.0, 0.5, 0.0]
"
            ),
        )
        .expect("the catalog");
        let settings = home.path().join("config.yaml");
        std::fs::write(
            &settings,
            "comfyui: http://127.0.0.1:9\ncatalogs:\n  - catalog.yaml\n",
        )
        .expect("the settings");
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

    async fn put(&self, path: &str, body: &Value) -> (u16, Value) {
        self.answer(self.http.put(self.server.url(path)).json(body))
            .await
    }

    async fn delete(&self, path: &str) -> (u16, Value) {
        self.answer(self.http.delete(self.server.url(path))).await
    }

    /// Brings a picture onto the shelf, and answers with its id.
    async fn brought(&self) -> Value {
        let url = self.server.url("/api/imports?name=sea.png");
        let (status, brought) = self
            .answer(
                self.http
                    .post(url)
                    .header("content-type", "image/png")
                    .body(png(48, 32)),
            )
            .await;
        assert_eq!(status, 201, "{brought}");
        brought["id"].clone()
    }

    /// Names a label, and answers with its id.
    async fn label(&self, name: &str) -> Value {
        let (status, label) = self.post("/api/labels", &json!({"name": name})).await;
        assert_eq!(status, 201, "{label}");
        label["id"].clone()
    }

    /// The ids of the pictures of the album `path` lists.
    async fn listed(&self, path: &str) -> (Vec<Value>, Value) {
        let (status, page) = self.get(path).await;
        assert_eq!(status, 200, "{page}");
        let ids = page["pictures"]
            .as_array()
            .expect("pictures")
            .iter()
            .map(|entry| entry["id"].clone())
            .collect();
        (ids, page["total"].clone())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pictures_are_put_in_the_album_labelled_and_listed_a_page_at_a_time() {
    let rig = Rig::start();
    let pictures = [
        rig.brought().await,
        rig.brought().await,
        rig.brought().await,
    ];
    let (sea, sky) = (rig.label("sea").await, rig.label("sky").await);
    let (status, put) = rig
        .put(&format!("/api/album/{}", pictures[0]), &json!(null))
        .await;
    assert_eq!(status, 200, "{put}");
    assert_eq!(
        (&put["kind"], &put["labels"], &put["small"]),
        (
            &json!("import"),
            &json!([]),
            &json!(format!("/api/finals/{}/small", pictures[0]))
        )
    );
    for (picture, label) in [
        (&pictures[1], &sea),
        (&pictures[2], &sea),
        (&pictures[2], &sky),
    ] {
        let (status, entry) = rig
            .put(
                &format!("/api/album/{picture}/labels/{label}"),
                &json!(null),
            )
            .await;
        assert_eq!(status, 200, "{entry}");
    }
    let (all, total) = rig.listed("/api/album").await;
    assert_eq!(
        all,
        [
            pictures[2].clone(),
            pictures[1].clone(),
            pictures[0].clone()
        ],
        "the last put in first"
    );
    assert_eq!(total, 3);
    let (of_sea, _) = rig.listed(&format!("/api/album?labels={sea}")).await;
    assert_eq!(of_sea, [pictures[2].clone(), pictures[1].clone()]);
    let (of_both, _) = rig.listed(&format!("/api/album?labels={sea},{sky}")).await;
    assert_eq!(of_both, [pictures[2].clone()], "every label asked for");
    let (second, total) = rig.listed("/api/album?offset=1&limit=1").await;
    assert_eq!((second, total), (vec![pictures[1].clone()], json!(3)));
    let (made, _) = rig.listed("/api/album?kind=gacha").await;
    assert!(made.is_empty());
    let (status, _) = rig.get("/api/album?labels=sea").await;
    assert_eq!(status, 400, "labels by their ids");
    // what another tool chooses by: the labels with their counts, and the small pictures
    let (_, labels) = rig.get("/api/labels").await;
    let counts: Vec<(&Value, &Value)> = labels["labels"]
        .as_array()
        .unwrap()
        .iter()
        .map(|label| (&label["name"], &label["count"]))
        .collect();
    assert_eq!(
        counts,
        [(&json!("sea"), &json!(2)), (&json!("sky"), &json!(1))]
    );
    assert_eq!(labels["album"], 3);
    let small = rig
        .http
        .get(
            rig.server
                .url(&format!("/api/finals/{}/small", pictures[2])),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(small.status().as_u16(), 200);

    // a label taken off leaves the picture in the album; taken out, it leaves the album
    let (_, entry) = rig
        .delete(&format!("/api/album/{}/labels/{sky}", pictures[2]))
        .await;
    assert_eq!(entry["labels"], json!([{"id": sea, "name": "sea"}]));
    let (status, _) = rig.delete(&format!("/api/album/{}", pictures[0])).await;
    assert_eq!(status, 204);
    let (status, _) = rig.get(&format!("/api/album/{}", pictures[0])).await;
    assert_eq!(status, 404);
    let (status, _) = rig.put("/api/album/987654", &json!(null)).await;
    assert_eq!(status, 404);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_label_is_named_once_renamed_and_let_go_of_leaving_its_pictures() {
    let rig = Rig::start();
    let picture = rig.brought().await;
    let sea = rig.label("sea").await;
    for (given, status) in [
        (json!({"name": "SEA"}), 409),
        (json!({"name": " "}), 400),
        (json!({"name": "a", "more": 1}), 400),
    ] {
        let (answered, told) = rig.post("/api/labels", &given).await;
        assert_eq!(answered, status, "{given}: {told}");
    }
    rig.put(&format!("/api/album/{picture}/labels/{sea}"), &json!(null))
        .await;
    let (status, renamed) = rig
        .put(
            &format!("/api/labels/{sea}"),
            &json!({"name": "ocean", "reading": "うみ"}),
        )
        .await;
    assert_eq!(
        (status, &renamed["name"], &renamed["count"]),
        (200, &json!("ocean"), &json!(1)),
        "{renamed}"
    );
    let (_, entry) = rig.get(&format!("/api/album/{picture}")).await;
    assert_eq!(entry["labels"][0]["name"], "ocean");
    let (status, _) = rig.delete(&format!("/api/labels/{sea}")).await;
    assert_eq!(status, 204);
    let (_, entry) = rig.get(&format!("/api/album/{picture}")).await;
    assert_eq!(entry["labels"], json!([]), "the picture stays in the album");
    let (status, _) = rig.delete(&format!("/api/labels/{sea}")).await;
    assert_eq!(status, 404);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_picture_kept_by_the_album_characters_or_templates_is_not_deleted_and_told_why_at_once() {
    let rig = Rig::start();
    let picture = rig.brought().await;
    rig.put(&format!("/api/album/{picture}"), &json!(null))
        .await;
    let (status, refused) = rig.delete(&format!("/api/finals/{picture}")).await;
    assert_eq!(status, 409, "{refused}");
    assert_eq!(
        refused["error"],
        format!(
            "picture {picture} cannot be deleted while it is in the album (take it out of the album)"
        )
    );
    let (status, character) = rig
        .post(
            "/api/characters",
            &json!({"name": "Mira", "pictures": [{"id": picture}]}),
        )
        .await;
    assert_eq!(status, 201, "{character}");
    let (status, template) = rig
        .post("/api/templates", &json!({"name": "night", "model": "p-image-oss",
                                         "prompt": "make <Picture 1> a night scene with <Picture 2>",
                                         "references": [picture]}))
        .await;
    assert_eq!(status, 201, "{template}");
    let (status, refused) = rig.delete(&format!("/api/finals/{picture}")).await;
    assert_eq!(status, 409);
    let told = refused["error"].as_str().unwrap();
    for named in [
        "cannot be deleted while it is in the album",
        "characters Mira",
        "templates night",
    ] {
        assert!(told.contains(named), "{told} does not tell {named}");
    }
    // let go of by each, it is deleted
    rig.delete(&format!("/api/album/{picture}")).await;
    rig.delete(&format!("/api/characters/{}", character["id"]))
        .await;
    rig.delete(&format!("/api/templates/{}", template["id"]))
        .await;
    let (status, _) = rig.delete(&format!("/api/finals/{picture}")).await;
    assert_eq!(status, 204);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_shelf_tells_of_each_picture_whether_it_is_in_the_album_and_its_labels() {
    let rig = Rig::start();
    let (kept, other) = (rig.brought().await, rig.brought().await);
    let sea = rig.label("sea").await;
    rig.put(&format!("/api/album/{kept}/labels/{sea}"), &json!(null))
        .await;
    let (_, shelf) = rig.get("/api/finals").await;
    let told: Vec<(&Value, &Value, &Value)> = shelf["finals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|made| (&made["id"], &made["album"], &made["labels"]))
        .collect();
    assert_eq!(
        told,
        [
            (&other, &json!(false), &json!([])),
            (&kept, &json!(true), &json!([{"id": sea, "name": "sea"}]))
        ]
    );
    let (_, one) = rig.get(&format!("/api/finals/{other}")).await;
    assert_eq!(
        (&one["added"], &one["small"]),
        (&Value::Null, &json!(format!("/api/finals/{other}/small")))
    );
    // a picture of the album is told by the album as by the shelf
    let (_, of_album) = rig.get(&format!("/api/album/{kept}")).await;
    let (_, of_shelf) = rig.get(&format!("/api/finals/{kept}")).await;
    assert_eq!(of_album, of_shelf);
}
