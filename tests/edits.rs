//! The shelf of finished pictures of the binary, and the edits made from it by a stand-in for
//! ComfyUI: pictures brought and refused, the pictures of an edit uploaded once into a folder
//! of its own and loaded by its graph, and a finished picture of a gacha edited by one model
//! and the result by another; and the tools, which cut a picture out and make it larger.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use listing::Listed;
use painter::Painter;
use server::Server;

#[path = "support/listing.rs"]
mod listing;
#[path = "support/painter.rs"]
mod painter;
#[path = "support/painter_graphs.rs"]
mod painter_graphs;
#[path = "support/server.rs"]
mod server;

const SUM: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// A model that draws gachas, and one of each family that edits pictures.
fn catalog() -> String {
    let file = |role: &str| {
        format!("{{url: https://example.com/f, sha256: {SUM}, size: 1, role: {role}}}")
    };
    format!(
        "\
files:
  diffusion_models/anima-one.safetensors: {model}
  diffusion_models/edit-one.safetensors: {model}
  checkpoints/xl-one.safetensors: {model}
  text_encoders/te.safetensors: {te}
  vae/vae.safetensors: {vae}
  diffusion_models/sr.safetensors: {model}
  ben3/sample-ben3.pth: {model}
tools:
  - id: test-sr
    kind: kandinsky-imagesr
    name: SR
    files: [{{path: diffusion_models/sr.safetensors}}, {{path: vae/vae.safetensors}}]
  - id: test-ben3
    kind: ben3
    name: BEN3
    files: [{{path: ben3/sample-ben3.pth}}]
models:
  - id: xl-one
    family: sdxl
    name: XL One
    files: [{{path: checkpoints/xl-one.safetensors}}]
    recommended: {{width: 1024, height: 1024, steps: 8, cfg: 5, sampler: euler, scheduler: normal}}
    gacha: {{cut: 0.3}}
  - id: anima-one
    family: anima
    name: Anima One
    files: [{{path: diffusion_models/anima-one.safetensors}}, {{path: text_encoders/te.safetensors}}, {{path: vae/vae.safetensors}}]
    recommended: {{width: 512, height: 768, steps: 8, cfg: 1, sampler: euler, scheduler: simple}}
    gacha: {{cut: 0.5}}
  - id: editor-p
    family: p-h3-image
    name: Editor P
    files: [{{path: diffusion_models/edit-one.safetensors}}, {{path: text_encoders/te.safetensors}}, {{path: vae/vae.safetensors}}]
    sigmas: [1.0, 0.5, 0.0]
    recommended: {{width: 1024, height: 1024, steps: 2, cfg: 1, sampler: euler, scheduler: simple}}
  - id: editor-qwen
    family: qwen-image-2.1
    name: Editor Qwen
    files: [{{path: diffusion_models/edit-one.safetensors}}, {{path: text_encoders/te.safetensors}}, {{path: vae/vae.safetensors}}]
    recommended: {{width: 1024, height: 1024, steps: 4, cfg: 1, sampler: euler, scheduler: simple}}
",
        model = file("model"),
        te = file("text_encoder"),
        vae = file("vae"),
    )
}

const LISTS: &[Listed] = &[
    (
        "UNETLoader",
        "unet_name",
        &[
            "anima-one.safetensors",
            "edit-one.safetensors",
            "sr.safetensors",
        ],
    ),
    ("KandinskySRModelLoader", "model_name", &["sr.safetensors"]),
    ("KandinskySRUpscale", "image", &[]),
    ("BEN3RemoveBackground", "model_name", &["sample-ben3.pth"]),
    ("CLIPLoader", "clip_name", &["te.safetensors"]),
    ("VAELoader", "vae_name", &["vae.safetensors"]),
    (
        "CheckpointLoaderSimple",
        "ckpt_name",
        &["xl-one.safetensors"],
    ),
    ("InpaintCropImproved", "image", &[]),
    ("InpaintStitchImproved", "stitcher", &[]),
];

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

/// The binary, at home in a directory of its own, drawing with the stand-in.
struct Rig {
    _home: tempfile::TempDir,
    painter: Painter,
    server: Server,
    http: reqwest::Client,
}

impl Rig {
    async fn start() -> Self {
        Self::with(LISTS).await
    }

    /// The binary with a stand-in that lists `lists`.
    async fn with(lists: &[Listed]) -> Self {
        let painter = Painter::start(lists, false).await;
        let home = tempfile::tempdir().expect("a home for the binary");
        std::fs::write(home.path().join("catalog.yaml"), catalog()).expect("the catalog");
        let settings = home.path().join("config.yaml");
        std::fs::write(
            &settings,
            format!(
                "comfyui: {}\ncatalogs: [catalog.yaml]\nmanage_models: false\n",
                painter.address
            ),
        )
        .expect("the settings");
        let server = Server::start(home.path(), |command| {
            command.arg("--config").arg(&settings);
        });
        Self {
            _home: home,
            painter,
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

    async fn bytes(&self, url: &str) -> (u16, Vec<u8>) {
        let answer = self.http.get(url).send().await.expect("an answer");
        let status = answer.status().as_u16();
        (status, answer.bytes().await.expect("a body").to_vec())
    }

    /// Brings `bytes` as `name`, a picture.
    async fn import(&self, name: &str, bytes: Vec<u8>) -> (u16, Value) {
        self.import_as(name, bytes, "image/png").await
    }

    /// Brings `bytes` as `name`, told to be of `kind` (its `Content-Type`).
    async fn import_as(&self, name: &str, bytes: Vec<u8>, kind: &str) -> (u16, Value) {
        let url = self.server.url(&format!("/api/imports?name={name}"));
        self.answer(self.http.post(url).header("content-type", kind).body(bytes))
            .await
    }

    /// What `path` answers once `holds` of it, waiting [`server::PATIENCE`] at most.
    async fn until(&self, path: &str, what: &str, holds: impl Fn(&Value) -> bool) -> Value {
        let deadline = std::time::Instant::now() + server::PATIENCE;
        let mut last = Value::Null;
        while std::time::Instant::now() < deadline {
            let (status, body) = self.get(path).await;
            if status == 200 && holds(&body) {
                return body;
            }
            last = body;
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        panic!("{path} never came to: {what}; it was {last}");
    }

    /// The finished picture of the one candidate of a gacha of `anima-one`.
    async fn finished_gacha(&self) -> Value {
        let asked =
            json!({"model": "anima-one", "positive": "a lighthouse", "count": 1, "seed": 3});
        let (status, gacha) = self.post("/api/gachas", &asked).await;
        assert_eq!(status, 201, "{gacha}");
        let candidate = gacha["candidates"][0]["id"].clone();
        self.until(&format!("/api/gachas/{}", gacha["id"]), "drawn", |gacha| {
            gacha["candidates"][0]["state"] == "done"
        })
        .await;
        let (status, finished) = self
            .post("/api/finals", &json!({"candidate": candidate}))
            .await;
        assert_eq!(status, 201, "{finished}");
        self.until(
            &format!("/api/finals/{}", finished["id"]),
            "drawn",
            |picture| picture["state"] == "done",
        )
        .await
    }

    /// Edit `id` once all its pictures are made.
    async fn made(&self, id: &Value) -> Value {
        self.until(&format!("/api/edits/{id}"), "made", |edit| {
            edit["finals"]
                .as_array()
                .is_some_and(|all| all.iter().all(|made| made["state"] == "done"))
        })
        .await
    }

    /// The name `LoadImage` loads finished picture `id` by, once uploaded.
    async fn upload_name(&self, id: &Value) -> String {
        let (status, png) = self
            .bytes(&self.server.url(&format!("/api/finals/{id}/picture")))
            .await;
        assert_eq!(status, 200, "finished picture {id}");
        self.uploaded_as(&png)
    }

    /// The name `LoadImage` loads `png` by, once uploaded: by its SHA-256 and the desk.
    fn uploaded_as(&self, png: &[u8]) -> String {
        let prefix = format!("image-desk/{:x}-", Sha256::digest(png));
        let world = self.painter.world();
        let names: Vec<&String> = world
            .uploads
            .iter()
            .map(|(name, _)| name)
            .filter(|name| name.starts_with(&prefix))
            .collect();
        assert!(!names.is_empty(), "{prefix} was never uploaded");
        assert!(
            names.iter().all(|name| *name == names[0]),
            "one name: {names:?}"
        );
        names[0].clone()
    }

    /// The sizes of what was uploaded as `name`, in order, once it was uploaded `times` times
    /// and the last of them wrote it over with a blank picture, which the desk does after the
    /// job that took it has ended; waiting [`server::PATIENCE`] at most.
    async fn written_over(&self, name: &str, times: usize) -> Vec<usize> {
        let deadline = std::time::Instant::now() + server::PATIENCE;
        loop {
            let last = self.painter.world().inputs.get(name).cloned();
            let uploads = self.uploads_of(name);
            if uploads.len() == times && last.is_some_and(|png| rgba(&png).0 == (1, 1)) {
                return uploads;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "{name} was not written over: {uploads:?}"
            );
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }

    /// The sizes of what was uploaded as `name`, in order.
    fn uploads_of(&self, name: &str) -> Vec<usize> {
        self.painter
            .world()
            .uploads
            .iter()
            .filter(|(uploaded, _)| uploaded == name)
            .map(|(_, size)| *size)
            .collect()
    }
}

/// The names `graph` loads its pictures by, in their order.
fn loaded(graph: &Value) -> Vec<String> {
    (1..)
        .map_while(|n| graph[format!("picture-{n}")]["inputs"]["image"].as_str())
        .map(str::to_owned)
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_picture_brought_is_kept_on_the_shelf_and_one_that_is_no_picture_is_refused() {
    let rig = Rig::start().await;
    let given = png(48, 32);
    let (status, brought) = rig.import("sea%20view.png", given.clone()).await;
    assert_eq!(status, 201, "{brought}");
    assert_eq!(
        (
            &brought["kind"],
            &brought["name"],
            &brought["width"],
            &brought["height"],
            &brought["state"],
            &brought["recipe"]
        ),
        (
            &json!("import"),
            &json!("sea view.png"),
            &json!(48),
            &json!(32),
            &json!("done"),
            &Value::Null
        )
    );
    let id = &brought["id"];
    let (status, whole) = rig
        .bytes(&rig.server.url(&format!("/api/finals/{id}/picture")))
        .await;
    assert_eq!((status, whole), (200, given));
    let (status, _) = rig
        .bytes(&rig.server.url(&format!("/api/finals/{id}/small")))
        .await;
    assert_eq!(status, 200);
    let (_, listed) = rig.get("/api/finals?kind=import").await;
    assert_eq!(listed["finals"][0]["id"], *id);
    let (_, listed) = rig.get("/api/finals?kind=edit").await;
    assert_eq!(listed["finals"], json!([]));

    let (status, refused) = rig.import("x.gif", b"GIF89a not a picture".to_vec()).await;
    assert_eq!(status, 400);
    assert!(
        refused["error"]
            .as_str()
            .unwrap()
            .contains("PNG, JPEG or WebP"),
        "{refused}"
    );
    let (status, _) = rig.import("broken.png", png(48, 32)[..60].to_vec()).await;
    assert_eq!(status, 400);
    // what a form of another page could send, which is told to be no picture
    for kind in [
        "text/plain",
        "application/x-www-form-urlencoded",
        "multipart/form-data",
    ] {
        let (status, refused) = rig.import_as("sea.png", png(8, 8), kind).await;
        assert_eq!(status, 415, "{kind}: {refused}");
        assert!(
            refused["error"].as_str().unwrap().contains("image/"),
            "{refused}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_finished_picture_is_edited_by_one_model_and_what_it_made_by_another() {
    let rig = Rig::start().await;
    let finished = rig.finished_gacha().await;
    let (_, brought) = rig.import("brought.png", png(64, 64)).await;
    let inputs = json!([finished["id"], brought["id"]]);
    let asked = json!({"model": "editor-p", "inputs": inputs, "count": 2, "seed": 9,
                       "prompt": "make <image1> a night scene, (sky:1.2)"});
    let (status, edit) = rig.post("/api/edits", &asked).await;
    assert_eq!(status, 201, "{edit}");
    assert_eq!(edit["recipe"]["inputs"], inputs);
    assert_eq!(
        edit["recipe"]["sent"]["positive"],
        "make <Picture 1> a night scene, sky"
    );
    assert_eq!(
        (
            &edit["recipe"]["settings"]["width"],
            &edit["recipe"]["settings"]["height"]
        ),
        (&json!(512), &json!(768)),
        "the size of the first picture"
    );
    let edit = rig.made(&edit["id"]).await;
    let made: Vec<(Value, Value)> = edit["finals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|made| (made["kind"].clone(), made["seed"].clone()))
        .collect();
    assert_eq!(
        made,
        [(json!("edit"), json!(9)), (json!("edit"), json!(10))]
    );

    let names = [
        rig.upload_name(&finished["id"]).await,
        rig.upload_name(&brought["id"]).await,
    ];
    let prompts = rig.painter.prompts();
    for prompt in &prompts[prompts.len() - 2..] {
        let graph = rig.painter.graph(prompt);
        assert_eq!(loaded(&graph), names);
        assert_eq!(graph["condition"]["class_type"], "PH3ImageConditioning");
    }
    for name in &names {
        let (folder, file) = name.split_once('/').unwrap();
        let url = format!(
            "{}/view?type=input&subfolder={folder}&filename={file}",
            rig.painter.address
        );
        assert_eq!(rig.bytes(&url).await.0, 200, "{name} is uploaded");
    }

    // what it made goes on to another model
    let result = edit["finals"][0]["id"].clone();
    let asked =
        json!({"model": "editor-qwen", "inputs": [result], "count": 1, "prompt": "add snow"});
    let (status, next) = rig.post("/api/edits", &asked).await;
    assert_eq!(status, 201, "{next}");
    let next = rig.made(&next["id"]).await;
    let graph = rig.painter.graph(rig.painter.prompts().last().unwrap());
    assert_eq!(graph["condition"]["class_type"], "TextEncodeQwenImage21");
    assert_eq!(loaded(&graph), [rig.upload_name(&result).await]);
    let (_, listed) = rig.get("/api/finals?kind=edit").await;
    assert_eq!(listed["finals"].as_array().unwrap().len(), 3);
    assert_eq!(listed["finals"][0]["id"], next["finals"][0]["id"]);

    // the picture it was made from may go once it is made, and is still named by it
    let path = format!("/api/finals/{}", finished["id"]);
    let status = rig.answer(rig.http.delete(rig.server.url(&path))).await.0;
    assert_eq!(status, 204);
    let (_, kept) = rig.get(&format!("/api/edits/{}", edit["id"])).await;
    assert_eq!(kept["recipe"]["inputs"], inputs);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_edit_is_refused_for_a_model_or_pictures_it_cannot_take() {
    let rig = Rig::start().await;
    let (_, brought) = rig.import("brought.png", png(64, 64)).await;
    let id = brought["id"].clone();
    let refused = |model: &str, inputs: Value| {
        let asked = json!({"model": model, "inputs": inputs, "count": 1, "prompt": "add snow"});
        let rig = &rig;
        async move { rig.post("/api/edits", &asked).await }
    };
    let (status, told) = refused("anima-one", json!([id])).await;
    assert_eq!(status, 400, "{told}");
    assert!(told["error"].as_str().unwrap().contains("gacha"), "{told}");
    let nine: Vec<Value> = (0..9).map(|_| id.clone()).collect();
    let (status, told) = refused("editor-p", json!(nine)).await;
    assert_eq!(status, 400, "{told}");
    assert!(
        told["error"].as_str().unwrap().contains("at most"),
        "{told}"
    );
    let (status, told) = refused("editor-p", json!([987_654])).await;
    assert_eq!(status, 404, "{told}");
    let asked = json!({"model": "editor-p", "positive": "a lighthouse", "count": 1});
    let (status, told) = rig.post("/api/gachas", &asked).await;
    assert_eq!(status, 400, "{told}");
    assert!(told["error"].as_str().unwrap().contains("edits"), "{told}");
    // from words alone, at the size recommended
    let (status, made) = refused("editor-qwen", json!([])).await;
    assert_eq!(status, 201, "{made}");
    assert_eq!(made["recipe"]["settings"]["width"], 1024);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_character_holds_pictures_of_the_shelf_and_is_found_for_the_family_of_the_model() {
    let rig = Rig::start().await;
    let (_, front) = rig.import("front.png", png(64, 96)).await;
    let (_, face) = rig.import("face.png", png(48, 48)).await;
    let given = json!({"name": "Sample One", "reading": "ミホン", "tags": "red hair, smile",
                       "description": "a girl with red hair", "voice_id": "voice-1",
                       "pictures": [{"id": front["id"], "role": "front"}, {"id": face["id"], "role": "face"}]});
    let (status, made) = rig.post("/api/characters", &given).await;
    assert_eq!(status, 201, "{made}");
    let id = made["id"].clone();
    let (_, fetched) = rig.get(&format!("/api/characters/{id}")).await;
    assert_eq!(
        fetched["pictures"][0],
        json!({"id": front["id"], "role": "front", "width": 64, "height": 96,
               "picture": format!("/api/finals/{}/picture", front["id"]),
               "small": format!("/api/finals/{}/small", front["id"])})
    );
    let url = rig
        .server
        .url(fetched["pictures"][1]["picture"].as_str().unwrap());
    assert_eq!(rig.bytes(&url).await.0, 200, "fetched as it is told");
    let (status, _) = rig
        .post("/api/characters", &json!({"name": "sample  one"}))
        .await;
    assert_eq!(status, 409, "the name is another's");

    // the tags for a model prompted with tags, the words for one prompted with words
    let insert = |model: &'static str| {
        let rig = &rig;
        async move {
            let (_, found) = rig
                .get(&format!("/api/tags/suggest?q=mihon&model={model}"))
                .await;
            let character = found["suggestions"]
                .as_array()
                .unwrap()
                .iter()
                .find(|found| found["kind"] == "character")
                .cloned()
                .expect("the character is a candidate");
            character["insert"].as_str().unwrap().to_owned()
        }
    };
    assert_eq!(insert("anima-one").await, "red hair, smile");
    assert_eq!(insert("editor-qwen").await, "a girl with red hair");

    // a picture it holds stays on the shelf, and goes on to an edit
    let path = format!("/api/finals/{}", front["id"]);
    let (status, refused) = rig.answer(rig.http.delete(rig.server.url(&path))).await;
    assert_eq!(status, 409);
    assert!(
        refused["error"].as_str().unwrap().contains("Sample One"),
        "{refused}"
    );
    let asked = json!({"model": "editor-p", "inputs": [face["id"], front["id"]], "count": 1,
                       "prompt": "the girl of <Picture 1> in a garden"});
    let (status, edit) = rig.post("/api/edits", &asked).await;
    assert_eq!(status, 201, "{edit}");
    rig.made(&edit["id"]).await;
    let (_, history) = rig.get("/api/history?kind=edit").await;
    assert_eq!(
        history["history"][0]["inputs"],
        json!([face["id"], front["id"]])
    );
    assert_eq!(history["history"][0]["edit"], edit["id"]);

    // turned round, then gone; the pictures stay
    let asked = json!({"pictures": [{"id": face["id"], "role": "smile"}]});
    let path = format!("/api/characters/{id}");
    let (status, after) = rig
        .answer(rig.http.patch(rig.server.url(&path)).json(&asked))
        .await;
    assert_eq!(status, 200, "{after}");
    assert_eq!(after["pictures"].as_array().unwrap().len(), 1);
    assert_eq!(after["tags"], "red hair, smile");
    let (status, _) = rig.answer(rig.http.delete(rig.server.url(&path))).await;
    assert_eq!(status, 204);
    let (status, _) = rig.get(&format!("/api/finals/{}", face["id"])).await;
    assert_eq!(status, 200);
    let (status, _) = rig
        .answer(
            rig.http
                .delete(rig.server.url(&format!("/api/finals/{}", front["id"]))),
        )
        .await;
    assert_eq!(status, 204, "held by none now");
}

/// A PNG of `width` by `height` whose pixels differ one from the next.
fn patterned(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("a header");
    let pixels: Vec<u8> = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            let value = |n: u32| u8::try_from(n % 251).expect("less than 251");
            [value(x * 7 + y), value(y * 5 + 3), value(x + y * 11)]
        })
        .collect();
    writer.write_image_data(&pixels).expect("the pixels");
    writer.finish().expect("a whole PNG");
    out
}

/// A mask of `width` by `height`, white where `paints`.
fn mask(width: u32, height: u32, paints: impl Fn(u32, u32) -> bool) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("a header");
    let mut pixels = Vec::new();
    for y in 0..height {
        for x in 0..width {
            pixels.push(if paints(x, y) { 255 } else { 0 });
        }
    }
    writer.write_image_data(&pixels).expect("the pixels");
    writer.finish().expect("a whole PNG");
    out
}

/// A PNG of 68 bytes that tells it is `width` by `height` (RGBA) and holds no picture.
fn claiming(width: u32, height: u32) -> Vec<u8> {
    let crc = |bytes: &[u8]| {
        let mut crc = u32::MAX;
        for &byte in bytes {
            crc ^= u32::from(byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xedb8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    };
    let chunk = |kind: &[u8], data: &[u8]| {
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        let mut out = u32::try_from(data.len())
            .expect("a short chunk")
            .to_be_bytes()
            .to_vec();
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc(&body).to_be_bytes());
        out
    };
    let mut header = width.to_be_bytes().to_vec();
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend(chunk(b"IHDR", &header));
    out.extend(chunk(b"IDAT", &[]));
    out.extend(chunk(b"IEND", &[]));
    out
}

/// `bytes` as a data URL of a PNG.
fn data_url(bytes: &[u8]) -> String {
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::from("data:image/png;base64,");
    for chunk in bytes.chunks(3) {
        let bits = chunk.iter().enumerate().fold(0_u32, |bits, (at, byte)| {
            bits | (u32::from(*byte) << (16 - 8 * at))
        });
        for at in 0..4 {
            if at <= chunk.len() {
                let index = usize::try_from((bits >> (18 - 6 * at)) & 63).expect("six bits");
                text.push(char::from(LETTERS[index]));
            } else {
                text.push('=');
            }
        }
    }
    text
}

/// The pixels of the PNG `png`, as RGB, with its width.
fn rgb(png: &[u8]) -> (u32, Vec<u8>) {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().expect("a PNG");
    let mut data = vec![0; reader.output_buffer_size().expect("a size")];
    let frame = reader.next_frame(&mut data).expect("its pixels");
    let channels = frame.color_type.samples();
    let pixels = data[..frame.buffer_size()]
        .chunks(channels)
        .flat_map(|pixel| pixel[..3].to_vec())
        .collect();
    (frame.width, pixels)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_picture_is_drawn_again_where_its_mask_paints_and_is_as_it_was_elsewhere() {
    let rig = Rig::start().await;
    let (_, models) = rig.get("/api/models").await;
    assert_eq!(models["inpaint"], true);
    let original = patterned(64, 48);
    let (_, brought) = rig.import("sea.png", original.clone()).await;
    let painted = mask(64, 48, |x, _| x < 32);
    let asked = json!({"picture": brought["id"], "mask": data_url(&painted), "model": "xl-one",
                       "positive": "a smile", "strength": 0.5, "count": 1, "seed": 4});
    let (status, inpaint) = rig.post("/api/inpaints", &asked).await;
    assert_eq!(status, 201, "{inpaint}");
    assert_eq!(
        (
            &inpaint["recipe"]["strength"],
            &inpaint["recipe"]["inputs"],
            &inpaint["finals"][0]["kind"]
        ),
        (&json!(0.5), &json!([brought["id"]]), &json!("edit"))
    );
    let inpaint = rig.made(&inpaint["id"]).await;
    let made = &inpaint["finals"][0];
    assert_eq!((&made["width"], &made["height"]), (&json!(64), &json!(48)));
    let url = rig
        .server
        .url(&format!("/api/finals/{}/picture", made["id"]));
    let (_, drawn) = rig.bytes(&url).await;
    let (width, drawn) = rgb(&drawn);
    let (_, before) = rgb(&original);
    let at = |pixels: &[u8], x: usize, y: usize| pixels[(y * 64 + x) * 3..][..3].to_vec();
    assert_eq!(width, 64);
    let mut changed = 0;
    for y in 0..48 {
        for x in 0..64 {
            if x >= 32 {
                assert_eq!(
                    at(&drawn, x, y),
                    at(&before, x, y),
                    "({x}, {y}) is as it was"
                );
            } else if at(&drawn, x, y) != at(&before, x, y) {
                changed += 1;
            }
        }
    }
    assert!(
        changed > 1000,
        "what the mask paints is drawn again: {changed}"
    );
    let graph = rig.painter.graph(rig.painter.prompts().last().unwrap());
    assert_eq!(graph["crop"]["class_type"], "InpaintCropImproved");
    let loaded = rig.uploaded_as(&painted);
    assert_eq!(
        graph["mask"]["inputs"]["image"], loaded,
        "the mask uploaded"
    );
    assert_eq!(graph["sigmas"]["inputs"]["denoise"], 0.5);

    let refused = |picture: Value, mask: Vec<u8>, model: &'static str| {
        let asked = json!({"picture": picture, "mask": data_url(&mask), "model": model,
                           "positive": "a smile", "count": 1});
        let rig = &rig;
        async move { rig.post("/api/inpaints", &asked).await }
    };
    let (status, told) = refused(brought["id"].clone(), mask(32, 48, |_, _| true), "xl-one").await;
    assert!(
        status == 400 && told["error"].as_str().unwrap().contains("64x48"),
        "{told}"
    );
    let (status, told) = refused(brought["id"].clone(), mask(64, 48, |_, _| true), "xl-one").await;
    assert!(
        status == 400 && told["error"].as_str().unwrap().contains("all"),
        "{told}"
    );
    let (status, told) = refused(brought["id"].clone(), mask(64, 48, |_, _| false), "xl-one").await;
    assert!(
        status == 400 && told["error"].as_str().unwrap().contains("nothing"),
        "{told}"
    );
    let (status, told) = refused(brought["id"].clone(), painted.clone(), "anima-one").await;
    assert!(
        status == 400 && told["error"].as_str().unwrap().contains("sdxl"),
        "{told}"
    );
    let (status, _) = refused(json!(987_654), painted, "xl-one").await;
    assert_eq!(status, 404);
    // a mask that tells it is a million pixels a side is refused before it is read
    let (status, told) = refused(
        brought["id"].clone(),
        claiming(1_000_000, 1_000_000),
        "xl-one",
    )
    .await;
    assert!(
        status == 400 && told["error"].as_str().unwrap().contains("1000000x1000000"),
        "{told}"
    );
    let (status, _) = rig.get("/api/finals").await;
    assert_eq!(status, 200, "the desk goes on");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_inpaint_is_refused_while_comfyui_lacks_its_nodes() {
    let lists: Vec<Listed> = LISTS
        .iter()
        .filter(|(node, _, _)| !node.starts_with("Inpaint"))
        .copied()
        .collect();
    let rig = Rig::with(&lists).await;
    let (_, models) = rig.get("/api/models").await;
    assert_eq!(models["inpaint"], false);
    let (_, brought) = rig.import("sea.png", patterned(64, 48)).await;
    let asked = json!({"picture": brought["id"], "mask": data_url(&mask(64, 48, |x, _| x < 8)),
                       "model": "xl-one", "positive": "a smile", "count": 1});
    let (status, told) = rig.post("/api/inpaints", &asked).await;
    assert_eq!(status, 409, "{told}");
    assert!(
        told["error"]
            .as_str()
            .unwrap()
            .contains("ComfyUI-Inpaint-CropAndStitch"),
        "{told}"
    );
    let (status, _) = rig
        .post(
            "/api/edits",
            &json!({"model": "editor-qwen", "prompt": "a lighthouse", "count": 1}),
        )
        .await;
    assert_eq!(status, 201, "the rest of the desk goes on");
}

/// The pixels of `png` as RGBA, with its size.
fn rgba(png: &[u8]) -> ((u32, u32), Vec<u8>) {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().expect("a PNG");
    let mut data = vec![0; reader.output_buffer_size().expect("a size")];
    let frame = reader.next_frame(&mut data).expect("its pixels");
    let channels = frame.color_type.samples();
    let pixels = data[..frame.buffer_size()]
        .chunks(channels)
        .flat_map(|pixel| match channels {
            4 => pixel.to_vec(),
            _ => vec![pixel[0], pixel[1], pixel[2], 255],
        })
        .collect();
    ((frame.width, frame.height), pixels)
}

/// Whether the WebP `webp` has alpha.
fn webp_alpha(webp: &[u8]) -> bool {
    image_webp::WebPDecoder::new(std::io::Cursor::new(webp))
        .expect("a WebP")
        .has_alpha()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_picture_is_cut_out_and_made_twice_as_large_keeping_what_is_transparent() {
    let rig = Rig::start().await;
    let (_, models) = rig.get("/api/models").await;
    // the tools of the test catalog, whose files the stand-in has
    let tools: Vec<(&Value, &Value, &Value)> = models["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| (&tool["id"], &tool["does"], &tool["available"]))
        .collect();
    assert_eq!(
        tools,
        [
            (&json!("test-sr"), &json!("upscale"), &json!(true)),
            (&json!("test-ben3"), &json!("cutout"), &json!(true))
        ]
    );
    let (_, brought) = rig.import("sea.png", patterned(64, 48)).await;
    let (status, cut) = rig
        .post("/api/cutouts", &json!({"picture": brought["id"]}))
        .await;
    assert_eq!(status, 201, "{cut}");
    assert_eq!(
        (
            &cut["recipe"]["tool"],
            &cut["recipe"]["model"],
            &cut["recipe"]["inputs"],
            &cut["finals"][0]["kind"]
        ),
        (
            &json!("cutout"),
            &json!("test-ben3"),
            &json!([brought["id"]]),
            &json!("edit")
        )
    );
    let cut = rig.made(&cut["id"]).await;
    let made = &cut["finals"][0];
    assert_eq!((&made["width"], &made["height"]), (&json!(64), &json!(48)));
    let graph = rig.painter.graph(rig.painter.prompts().last().unwrap());
    assert_eq!(graph["cutout"]["class_type"], "BEN3RemoveBackground");
    assert_eq!(graph["cutout"]["inputs"]["model_name"], "sample-ben3.pth");
    assert_eq!(
        graph["load"]["inputs"]["image"],
        rig.upload_name(&brought["id"]).await
    );
    // kept, served and shrunk with its transparency
    let (_, whole) = rig
        .bytes(
            &rig.server
                .url(&format!("/api/finals/{}/picture", made["id"])),
        )
        .await;
    let ((width, _), pixels) = rgba(&whole);
    let alpha =
        |pixels: &[u8], width: u32, x: u32, y: u32| pixels[((y * width + x) * 4 + 3) as usize];
    assert_eq!(
        (alpha(&pixels, width, 2, 2), alpha(&pixels, width, 60, 40)),
        (255, 0)
    );
    let (_, small) = rig
        .bytes(&rig.server.url(&format!("/api/finals/{}/small", made["id"])))
        .await;
    assert!(
        webp_alpha(&small),
        "its small picture is transparent where it is"
    );

    // made twice as large, it stays transparent where it was
    let (status, larger) = rig
        .post("/api/upscales", &json!({"picture": made["id"]}))
        .await;
    assert_eq!(status, 201, "{larger}");
    assert_eq!(
        (&larger["recipe"]["tool"], &larger["recipe"]["model"]),
        (&json!("upscale"), &json!("test-sr"))
    );
    let larger = rig.made(&larger["id"]).await;
    let made_larger = &larger["finals"][0];
    assert_eq!(
        (&made_larger["width"], &made_larger["height"]),
        (&json!(128), &json!(96))
    );
    let graph = rig.painter.graph(rig.painter.prompts().last().unwrap());
    assert_eq!(graph["upscale"]["class_type"], "KandinskySRUpscale");
    assert_eq!(graph["upscale"]["inputs"]["upscale_factor"], "2");
    assert_eq!(graph["model"]["inputs"]["model_name"], "sr.safetensors");
    let (_, whole) = rig
        .bytes(
            &rig.server
                .url(&format!("/api/finals/{}/picture", made_larger["id"])),
        )
        .await;
    let ((width, height), pixels) = rgba(&whole);
    assert_eq!((width, height), (128, 96));
    assert_eq!(
        (alpha(&pixels, width, 4, 4), alpha(&pixels, width, 120, 90)),
        (255, 0)
    );
    // both are on the shelf as edits, and neither is a prompt of the history
    let (_, listed) = rig.get("/api/finals?kind=edit").await;
    assert_eq!(listed["finals"].as_array().unwrap().len(), 2);
    let (_, history) = rig.get("/api/history").await;
    assert_eq!(history["history"], json!([]), "{history}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cutout_background_and_four_times_upscale_options_apply() {
    let rig = Rig::start().await;
    let (_, brought) = rig.import("sea.png", patterned(64, 48)).await;

    // custom tool options: white background cutout and 4x upscale with custom creativity
    let (status, white_cut) = rig
        .post(
            "/api/cutouts",
            &json!({"picture": brought["id"], "background": "white"}),
        )
        .await;
    assert_eq!(status, 201, "{white_cut}");
    assert_eq!(white_cut["recipe"]["tool_options"]["background"], "white");
    let white_cut = rig.made(&white_cut["id"]).await;
    let g_white = rig.painter.graph(rig.painter.prompts().last().unwrap());
    assert_eq!(g_white["cutout"]["inputs"]["background"], "white");
    let (_, white_png) = rig
        .bytes(&rig.server.url(&format!(
            "/api/finals/{}/picture",
            white_cut["finals"][0]["id"]
        )))
        .await;
    let ((w_w, _), w_px) = rgba(&white_png);
    let idx = ((40 * w_w + 60) * 4) as usize;
    assert_eq!(w_px[idx + 3], 255, "solid background cutout is opaque");
    let (_, white_small) = rig
        .bytes(&rig.server.url(&format!(
            "/api/finals/{}/small",
            white_cut["finals"][0]["id"]
        )))
        .await;
    assert!(
        !webp_alpha(&white_small),
        "opaque cutout small WebP has no alpha"
    );

    let (status, up4) = rig
        .post(
            "/api/upscales",
            &json!({"picture": brought["id"], "scale": 4, "creativity": 6}),
        )
        .await;
    assert_eq!(status, 201, "{up4}");
    assert_eq!(up4["recipe"]["tool_options"]["scale"], 4);
    assert_eq!(up4["recipe"]["tool_options"]["creativity"], 6);
    let up4 = rig.made(&up4["id"]).await;
    assert_eq!(
        (&up4["finals"][0]["width"], &up4["finals"][0]["height"]),
        (&json!(256), &json!(192))
    );
    let g_up4 = rig.painter.graph(rig.painter.prompts().last().unwrap());
    assert_eq!(g_up4["upscale"]["inputs"]["upscale_factor"], "4");
    assert_eq!(g_up4["upscale"]["inputs"]["creativity"], 6);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_tool_is_refused_without_its_nodes_or_files_or_for_a_picture_too_large() {
    let lists: Vec<Listed> = LISTS
        .iter()
        .filter(|(node, _, _)| !node.starts_with("KandinskySR"))
        .map(|&(node, input, names)| {
            if node == "BEN3RemoveBackground" {
                (node, input, &[] as &'static [&'static str])
            } else {
                (node, input, names)
            }
        })
        .collect();
    let rig = Rig::with(&lists).await;
    let (_, models) = rig.get("/api/models").await;
    assert_eq!(
        (
            &models["tools"][0]["nodes"],
            &models["tools"][0]["available"]
        ),
        (&json!(false), &json!(false))
    );
    assert_eq!(
        models["tools"][1]["missing"],
        json!(["ben3/sample-ben3.pth"])
    );
    let (_, brought) = rig.import("sea.png", patterned(64, 48)).await;
    let (status, told) = rig
        .post("/api/upscales", &json!({"picture": brought["id"]}))
        .await;
    assert_eq!(status, 409, "{told}");
    assert!(
        told["error"]
            .as_str()
            .unwrap()
            .contains("ComfyUI-KSR-Unofficial"),
        "{told}"
    );
    let (status, told) = rig
        .post("/api/cutouts", &json!({"picture": brought["id"]}))
        .await;
    assert_eq!(status, 400, "{told}");
    assert!(
        told["error"]
            .as_str()
            .unwrap()
            .contains("does not have ben3/"),
        "{told}"
    );
    let (status, _) = rig.post("/api/cutouts", &json!({"picture": 987_654})).await;
    assert_eq!(status, 404);
    let (status, told) = rig
        .post(
            "/api/cutouts",
            &json!({"picture": brought["id"], "tool": "test-sr"}),
        )
        .await;
    assert_eq!(status, 400, "{told}");

    // twice as large is more than a picture of the shelf
    let rig = Rig::start().await;
    let (status, wide) = rig.import("wide.png", png(4100, 16)).await;
    assert_eq!(status, 201, "{wide}");
    let (status, told) = rig
        .post("/api/upscales", &json!({"picture": wide["id"]}))
        .await;
    assert_eq!(status, 400, "{told}");
    assert!(told["error"].as_str().unwrap().contains("8192"), "{told}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_an_edit_left_in_comfyui_is_taken_out_once_no_job_takes_it() {
    let rig = Rig::start().await;
    let original = patterned(64, 48);
    let (_, brought) = rig.import("sea.png", original.clone()).await;
    let asked = json!({"model": "editor-p", "inputs": [brought["id"]],
                       "prompt": "make <Picture 1> a night scene", "count": 2, "seed": 3});
    let (status, edit) = rig.post("/api/edits", &asked).await;
    assert_eq!(status, 201, "{edit}");
    rig.made(&edit["id"]).await;
    let name = rig.uploaded_as(&original);
    // uploaded once for both pictures of the edit, and written over once both were made
    let uploads = rig.written_over(&name, 2).await;
    let blank = uploads[1];
    assert_eq!(uploads, [original.len(), blank]);
    let written = rig.painter.world().inputs[&name].clone();
    assert_eq!(
        rgba(&written),
        ((1, 1), vec![0, 0, 0, 0]),
        "one transparent pixel"
    );
    // and the prompts of both are gone from the history of ComfyUI
    let prompts = rig.painter.prompts();
    assert_eq!(prompts.len(), 2);
    let forgotten = rig.painter.world().forgotten.clone();
    for prompt in &prompts {
        assert!(forgotten.contains(prompt), "{prompt} of {forgotten:?}");
        assert!(!rig.painter.world().history.contains_key(prompt));
    }
    // edited again, it is uploaded again
    let (_, again) = rig
        .post(
            "/api/edits",
            &json!({"model": "editor-p", "inputs": [brought["id"]],
                       "prompt": "make <Picture 1> a winter scene", "count": 1, "seed": 9}),
        )
        .await;
    rig.made(&again["id"]).await;
    assert_eq!(
        rig.written_over(&name, 4).await,
        [original.len(), blank, original.len(), blank]
    );
    let graph = rig.painter.graph(rig.painter.prompts().last().unwrap());
    assert!(
        loaded(&graph).contains(&name),
        "the picture uploaded anew is loaded: {graph}"
    );
    // the mask of an inpaint, likewise
    let painted = mask(64, 48, |x, _| x < 32);
    let asked = json!({"picture": brought["id"], "mask": data_url(&painted), "model": "xl-one",
                       "positive": "a smile", "count": 1, "seed": 4});
    let (_, inpaint) = rig.post("/api/inpaints", &asked).await;
    rig.made(&inpaint["id"]).await;
    let name = rig.uploaded_as(&painted);
    let uploads = rig.written_over(&name, 2).await;
    assert_eq!(
        uploads,
        [painted.len(), blank],
        "written over once the inpaint was made"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn img2img_redraws_a_picture_records_lineage_and_refuses_bad_requests() {
    let rig = Rig::start().await;
    let (_, brought) = rig.import("sea.png", patterned(512, 512)).await;
    let asked = json!({
        "picture": brought["id"],
        "model": "xl-one",
        "positive": "a smiling girl, blue dress",
        "negative": "blurry",
        "denoise": 0.6,
        "count": 2,
        "seed": 10
    });
    let (status, made) = rig.post("/api/img2img", &asked).await;
    assert_eq!(status, 201, "{made}");
    assert_eq!(made["recipe"]["inputs"], json!([brought["id"]]));
    assert_eq!(made["recipe"]["strength"], json!(0.6));
    assert_eq!(made["recipe"]["masked"], json!(false));
    assert_eq!(made["finals"].as_array().expect("finals").len(), 2);

    let done = rig.made(&made["id"]).await;
    assert_eq!(done["finals"][0]["state"], "done");
    assert_eq!(done["finals"][1]["state"], "done");

    let graph = rig
        .painter
        .graph(rig.painter.prompts().last().expect("prompt"));
    assert_eq!(graph["picture-1"]["class_type"], "LoadImage");
    assert_eq!(graph["encode"]["class_type"], "VAEEncode");
    assert_eq!(graph["sigmas"]["inputs"]["denoise"], json!(0.6));
    assert!(
        graph.get("crop").is_none(),
        "img2img must not use inpaint crop"
    );

    // Validation refusals: denoise out of range, non-SDXL model, bad width, missing picture.
    for bad in [
        json!({"picture": brought["id"], "model": "xl-one", "positive": "sky", "denoise": 0.0, "count": 1}),
        json!({"picture": brought["id"], "model": "xl-one", "positive": "sky", "denoise": 1.05, "count": 1}),
        json!({"picture": brought["id"], "model": "anima-one", "positive": "sky", "denoise": 0.6, "count": 1}),
        json!({"picture": brought["id"], "model": "xl-one", "positive": "sky", "denoise": 0.6, "width": 513, "count": 1}),
    ] {
        let (code, body) = rig.post("/api/img2img", &bad).await;
        assert_eq!(code, 400, "{bad}: {body}");
    }
    let (code, _) = rig
        .post(
            "/api/img2img",
            &json!({"picture": 987_654, "model": "xl-one", "positive": "sky", "denoise": 0.6, "count": 1}),
        )
        .await;
    assert_eq!(code, 404);
}

const IDEOGRAM_V047_LISTS: &[Listed] = &[
    ("UNETLoader", "unet_name", &["ideogram-4.6.safetensors"]),
    ("CLIPLoader", "clip_name", &["qwen3vl.safetensors"]),
    ("VAELoader", "vae_name", &["flux2-vae.safetensors"]),
    (
        "LoraLoaderModelOnly",
        "lora_name",
        &[
            "Ideogram-4.6/realism.safetensors",
            "Ideogram-4.6/turbotime.safetensors",
            "Ideogram-4.6/magic.safetensors",
        ],
    ),
    ("Ideogram4Scheduler", "steps", &[]),
];

const IDEOGRAM_V048_LISTS: &[Listed] = &[
    ("UNETLoader", "unet_name", &["ideogram-4.6.safetensors"]),
    ("CLIPLoader", "clip_name", &["qwen3vl.safetensors"]),
    ("VAELoader", "vae_name", &["flux2-vae.safetensors"]),
    (
        "LoraLoaderModelOnly",
        "lora_name",
        &[
            "Ideogram-4.6/realism.safetensors",
            "Ideogram-4.6/turbotime.safetensors",
            "Ideogram-4.6/magic.safetensors",
        ],
    ),
    ("Ideogram4Scheduler", "alpha", &[]),
    ("Ideogram46Snapback", "image", &[]),
    ("Ideogram46MagicPrompt", "clip", &[]),
];

async fn start_ideogram_rig(lists: &[Listed]) -> Rig {
    let file = |role: &str| {
        format!("{{url: https://example.com/f, sha256: {SUM}, size: 1, role: {role}}}")
    };
    let cat = format!(
        "\
files:
  diffusion_models/ideogram-4.6.safetensors: {model}
  text_encoders/qwen3vl.safetensors: {te}
  vae/flux2-vae.safetensors: {vae}
  loras/Ideogram-4.6/realism.safetensors: {lora}
  loras/Ideogram-4.6/turbotime.safetensors: {lora}
  loras/Ideogram-4.6/magic.safetensors: {lora}
models:
  - id: ideogram-4.6-realism
    family: ideogram-4.6
    name: Ideogram 4.6 Realism
    files:
      - path: diffusion_models/ideogram-4.6.safetensors
      - path: text_encoders/qwen3vl.safetensors
      - path: vae/flux2-vae.safetensors
      - path: loras/Ideogram-4.6/realism.safetensors
        strength: 0.75
      - path: loras/Ideogram-4.6/magic.safetensors
        target: magic-prompt
    recommended: {{width: 1024, height: 1024, steps: 12, cfg: 1, sampler: euler, scheduler: simple}}
  - id: ideogram-4.6-realism-turbotime
    family: ideogram-4.6
    name: Ideogram 4.6 Realism TurboTime
    files:
      - path: diffusion_models/ideogram-4.6.safetensors
      - path: text_encoders/qwen3vl.safetensors
      - path: vae/flux2-vae.safetensors
      - path: loras/Ideogram-4.6/realism.safetensors
        strength: 0.75
      - path: loras/Ideogram-4.6/turbotime.safetensors
        strength: 1.0
      - path: loras/Ideogram-4.6/magic.safetensors
        target: magic-prompt
    recommended: {{width: 1024, height: 1024, steps: 4, cfg: 1, sampler: euler, scheduler: simple}}
",
        model = file("model"),
        te = file("text_encoder"),
        vae = file("vae"),
        lora = file("lora"),
    );
    let painter = Painter::start(lists, false).await;
    let home = tempfile::tempdir().expect("home");
    std::fs::write(home.path().join("catalog.yaml"), cat).expect("catalog");
    let settings = home.path().join("config.yaml");
    std::fs::write(
        &settings,
        format!(
            "comfyui: {}\ncatalogs: [catalog.yaml]\nmanage_models: false\n",
            painter.address
        ),
    )
    .expect("settings");
    let server = Server::start(home.path(), |command| {
        command.arg("--config").arg(&settings);
    });
    Rig {
        _home: home,
        painter,
        server,
        http: reqwest::Client::new(),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ideogram_46_edits_are_refused_on_comfyui_v047() {
    let rig = start_ideogram_rig(IDEOGRAM_V047_LISTS).await;
    let (_, pic) = rig.import("photo.png", png(512, 512)).await;
    let (status, body) = rig
        .post(
            "/api/edits",
            &json!({
                "model": "ideogram-4.6-realism",
                "inputs": [pic["id"]],
                "prompt": "<Picture 1>の空を夜にして",
                "count": 1
            }),
        )
        .await;
    assert_eq!(status, 409, "{body}");
    assert!(
        body["error"]
            .as_str()
            .unwrap_or_default()
            .contains("Ideogram46Snapback"),
        "{body}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ideogram_46_edits_support_magic_prompt_snapback_json_and_comparison() {
    let rig = start_ideogram_rig(IDEOGRAM_V048_LISTS).await;
    let (_, pic) = rig.import("photo.png", png(500, 600)).await;
    let (status, many) = rig
        .post(
            "/api/edits/many",
            &json!({
                "models": ["ideogram-4.6-realism", "ideogram-4.6-realism-turbotime"],
                "inputs": [pic["id"]],
                "prompt": "<Picture 1>の空を夕焼けにして",
                "count": 1,
                "seed": 42
            }),
        )
        .await;
    assert_eq!(status, 201, "{many}");
    let edits = many["edits"].as_array().unwrap();
    assert_eq!(edits.len(), 2);
    rig.made(&edits[0]["id"]).await;
    rig.made(&edits[1]["id"]).await;
    let prompts = rig.painter.prompts();
    assert_eq!(prompts.len(), 2);
    let g0 = rig.painter.graph(&prompts[0]);
    let g1 = rig.painter.graph(&prompts[1]);
    assert_eq!(g0["sigmas"]["inputs"]["steps"], 12);
    assert_eq!(g1["sigmas"]["inputs"]["steps"], 4);
    assert_eq!(
        g0["magic-prompt"]["inputs"]["prompt"],
        "image 1の空を夕焼けにして"
    );
    assert_eq!(g0["positive"]["inputs"]["clip"], json!(["text-encoder", 0]));
    assert_eq!(g0["snapback"]["class_type"], "Ideogram46Snapback");
    assert!(g0.get("lora-2").is_none());
    assert_eq!(
        g1["lora-2"]["inputs"]["lora_name"],
        "Ideogram-4.6/turbotime.safetensors"
    );

    let json_prompt =
        "{\n  \"instruction_caption\": \"Change sky of <Picture 1> to night, starry\"\n}";
    let (status_json, edit_json) = rig
        .post(
            "/api/edits",
            &json!({
                "model": "ideogram-4.6-realism-turbotime",
                "inputs": [pic["id"]],
                "prompt": json_prompt,
                "count": 1,
                "seed": 77,
                "snapback": false
            }),
        )
        .await;
    assert_eq!(status_json, 201, "{edit_json}");
    rig.made(&edit_json["id"]).await;
    let g_json = rig.painter.graph(rig.painter.prompts().last().unwrap());
    assert!(g_json.get("magic-prompt").is_none(), "{g_json}");
    assert!(g_json.get("snapback").is_none(), "{g_json}");
    let sent_text = g_json["positive"]["inputs"]["text"].as_str().unwrap();
    let parsed: Value = serde_json::from_str(sent_text).expect("valid JSON preserved");
    assert_eq!(
        parsed["instruction_caption"],
        "Change sky of image 1 to night, starry"
    );
}
