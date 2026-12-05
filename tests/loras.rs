//! The LoRAs of the binary, installed from a stand-in for Civitai into a models folder of its
//! own and drawn with by a stand-in for ComfyUI: the fetch, stopped, kept over a restart and
//! taken up again; their names; the prompts that name them; the gachas refused for them; and
//! the key of Civitai, which is never told.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

use listing::Listed;
use painter::Painter;
use publisher::{Publisher, Route};
use server::Server;

#[path = "support/listing.rs"]
mod listing;
#[path = "support/painter.rs"]
mod painter;
#[path = "support/painter_graphs.rs"]
mod painter_graphs;
#[path = "support/publisher.rs"]
mod publisher;
#[path = "support/server.rs"]
mod server;

/// A key of Civitai of no account.
const KEY: &str = "made-up-key-of-the-test";

const SUM: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// The version of the made-up LoRA of Anima, and one of a family the desk does not know.
const ANIMA: u64 = 2002;
const UNKNOWN: u64 = 2003;

/// A model of Anima and one of MOSS Image, which the stand-in for ComfyUI has.
fn catalog() -> String {
    let file = |role: &str| {
        format!("{{url: https://example.com/f, sha256: {SUM}, size: 1, role: {role}}}")
    };
    format!(
        "\
files:
  diffusion_models/anima-one.safetensors: {model}
  diffusion_models/moss-one.safetensors: {model}
  text_encoders/te.safetensors: {te}
  vae/vae.safetensors: {vae}
models:
  - id: anima-one
    family: anima
    name: Anima One
    files: [{{path: diffusion_models/anima-one.safetensors}}, {{path: text_encoders/te.safetensors}}, {{path: vae/vae.safetensors}}]
    recommended: {{width: 512, height: 768, steps: 8, cfg: 1, sampler: euler, scheduler: simple}}
    gacha: {{cut: 0.5}}
  - id: moss-one
    family: moss-image
    name: Moss One
    files: [{{path: diffusion_models/moss-one.safetensors}}, {{path: text_encoders/te.safetensors}}, {{path: vae/vae.safetensors}}]
    recommended: {{width: 512, height: 512, steps: 8, cfg: 2.5, sampler: er_sde, scheduler: simple}}
    gacha: {{cut: 0.5}}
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
        &["anima-one.safetensors", "moss-one.safetensors"],
    ),
    ("CLIPLoader", "clip_name", &["te.safetensors"]),
    ("VAELoader", "vae_name", &["vae.safetensors"]),
];

/// The file of a made-up LoRA: bytes of no meaning.
fn lora_file(seed: u8) -> Vec<u8> {
    (0..64 * 1024u32)
        .map(|at| u8::try_from(at % 251).expect("less than 251") ^ seed)
        .collect()
}

/// What the stand-in for Civitai tells of version `id` of model 2001, made for `base`.
fn version(base_url: &str, id: u64, base: &str, file: &[u8]) -> Vec<u8> {
    let sha = format!("{:X}", Sha256::digest(file));
    json!({
        "id": id, "modelId": 2001, "name": "v1", "baseModel": base,
        "trainedWords": ["sample lighthouse"],
        "model": {"name": "Sample Lighthouse Style", "type": "LORA", "nsfw": false},
        "files": [{
            "name": "sample.safetensors", "type": "Model", "primary": true,
            "sizeKB": f64::from(u32::try_from(file.len()).expect("a small file")) / 1024.0,
            "metadata": {"format": "SafeTensor"}, "hashes": {"SHA256": sha},
            "downloadUrl": format!("{base_url}/files/{id}"),
        }],
        "images": [
            {"url": format!("{base_url}/images/a.jpeg"), "nsfwLevel": 4},
            {"url": format!("{base_url}/images/b.jpeg"), "nsfwLevel": 1},
        ],
    })
    .to_string()
    .into_bytes()
}

/// The binary, at home in a directory of its own, installing from the stand-in for Civitai
/// into the models folder `models` of its home when `models`, drawing with the stand-in for
/// ComfyUI.
struct Rig {
    home: tempfile::TempDir,
    civitai: Publisher,
    painter: Painter,
    server: Option<Server>,
    http: reqwest::Client,
}

impl Rig {
    async fn start(models: bool) -> Self {
        let painter = Painter::start(LISTS, false).await;
        let civitai = Publisher::start(Vec::new());
        let home = tempfile::tempdir().expect("a home for the binary");
        std::fs::write(home.path().join("catalog.yaml"), catalog()).expect("the catalog");
        let folder = if models {
            "comfyui_models: models\n"
        } else {
            ""
        };
        std::fs::write(
            home.path().join("config.yaml"),
            format!(
                "comfyui: {}\ncatalogs: [catalog.yaml]\nmanage_models: false\n{folder}",
                painter.address
            ),
        )
        .expect("the settings");
        let mut rig = Self {
            home,
            civitai,
            painter,
            server: None,
            http: reqwest::Client::new(),
        };
        rig.restart();
        // ComfyUI lists the LoRA of version 2002 where this desk installs it
        let listed: &'static str = Box::leak(rig.lora_name(2002).into_boxed_str());
        let names: &'static [&'static str] = Box::leak(Box::new([listed]));
        rig.painter
            .world()
            .lists
            .push(("LoraLoaderModelOnly", "lora_name", names));
        rig
    }

    /// The folder of the LoRAs of this desk, in `loras/`: the number of its database.
    fn folder(&self) -> String {
        let database = self.home.path().join("state/image-desk/image-desk.sqlite3");
        let instance: i64 = rusqlite::Connection::open(database)
            .expect("the database of the desk")
            .query_row("SELECT instance FROM desk", [], |row| row.get(0))
            .expect("its number");
        format!("image-desk/{:016x}", instance.cast_unsigned())
    }

    /// The name ComfyUI lists the LoRA of version `id` by, as this desk installs it.
    fn lora_name(&self, id: u64) -> String {
        format!("{}/civitai-{id}.safetensors", self.folder())
    }

    /// Ends the binary as a crash would, if it runs, and starts it again.
    fn restart(&mut self) {
        self.server = None;
        let settings = self.home.path().join("config.yaml");
        let civitai = self.civitai.base.clone();
        self.server = Some(Server::start(self.home.path(), |command| {
            // where a build for tests takes the stand-in for Civitai as Civitai
            command
                .arg("--config")
                .arg(&settings)
                .env("IMAGE_DESK_CIVITAI_STAND_IN", &civitai);
        }));
    }

    fn url(&self, path: &str) -> String {
        self.server.as_ref().expect("the binary runs").url(path)
    }

    /// The file of version `id` in the models folder.
    fn file(&self, id: u64) -> PathBuf {
        self.home
            .path()
            .join(format!("models/loras/{}", self.lora_name(id)))
    }

    fn part(&self, id: u64) -> PathBuf {
        let mut part = self.file(id).into_os_string();
        part.push(".part");
        part.into()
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
        self.answer(self.http.get(self.url(path))).await
    }

    async fn post(&self, path: &str, body: &Value) -> (u16, Value) {
        self.answer(self.http.post(self.url(path)).json(body)).await
    }

    /// The status and the bytes of what the desk answers at `path`.
    async fn bytes(&self, path: &str) -> (u16, Vec<u8>) {
        let answer = self
            .http
            .get(self.url(path))
            .send()
            .await
            .expect("an answer");
        let status = answer.status().as_u16();
        (status, answer.bytes().await.expect("a body").to_vec())
    }

    async fn patch(&self, path: &str, body: &Value) -> (u16, Value) {
        self.answer(self.http.patch(self.url(path)).json(body))
            .await
    }

    async fn put(&self, path: &str, body: &Value) -> (u16, Value) {
        self.answer(self.http.put(self.url(path)).json(body)).await
    }

    async fn delete(&self, path: &str) -> u16 {
        self.answer(self.http.delete(self.url(path))).await.0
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

    /// LoRA `id` once it is in `state`.
    async fn lora_in(&self, id: &Value, state: &str) -> Value {
        self.until(&format!("/api/loras/{id}"), state, |lora| {
            lora["state"] == state
        })
        .await
    }

    /// What `prompt` is to model `model`.
    async fn preview(&self, model: &str, prompt: &str) -> Value {
        let (status, read) = self
            .post(
                "/api/prompts/preview",
                &json!({"model": model, "positive": prompt}),
            )
            .await;
        assert_eq!(status, 200, "{read}");
        read["positive"].clone()
    }

    /// Asks for a gacha of one candidate of `model` from seed 7.
    async fn gacha(&self, model: &str, prompt: &str) -> (u16, Value) {
        self.post(
            "/api/gachas",
            &json!({"model": model, "positive": prompt, "count": 1, "seed": 7}),
        )
        .await
    }
}

/// The LoRA loaders of `graph`: the name and strength of each.
fn loras(graph: &Value) -> Vec<(Value, Value)> {
    let mut loaders: Vec<(&String, &Value)> = graph
        .as_object()
        .expect("a graph")
        .iter()
        .filter(|(id, _)| id.starts_with("user-lora-"))
        .collect();
    loaders.sort_by_key(|(id, _)| *id);
    loaders
        .into_iter()
        .map(|(_, node)| {
            assert_eq!(node["class_type"], "LoraLoaderModelOnly", "{node}");
            (
                node["inputs"]["lora_name"].clone(),
                node["inputs"]["strength_model"].clone(),
            )
        })
        .collect()
}

impl Rig {
    /// Has the stand-in for Civitai tell of version `id` of model 2001, made for `base`, and
    /// answer its `file`: the whole of it, or half until it is let go when `held`.
    fn publish(&self, id: u64, base: &str, file: Vec<u8>, held: bool) {
        let base_url = self.civitai.base.clone();
        self.civitai.set(
            &format!("/api/v1/model-versions/{id}"),
            Route::Body(version(&base_url, id, base, &file)),
        );
        let route = if held {
            Route::Held(file)
        } else {
            Route::Body(file)
        };
        self.civitai.set(&format!("/files/{id}"), route);
    }

    /// Installs version `id` as `name`, and answers the id of the LoRA once it is fetched.
    async fn installed(&self, id: u64, name: &str) -> Value {
        let source = format!("{}/models/2001?modelVersionId={id}", self.civitai.base);
        let (status, lora) = self
            .post("/api/loras", &json!({"source": source, "name": name}))
            .await;
        assert_eq!(status, 201, "{lora}");
        self.lora_in(&lora["id"], "ready").await["id"].clone()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lora_is_fetched_stopped_kept_over_a_restart_taken_up_again_and_removed_with_its_file() {
    let mut rig = Rig::start(true).await;
    let base = rig.civitai.base.clone();
    let model = json!({"id": 2001, "name": "Sample Lighthouse Style", "type": "LORA",
                       "nsfw": false, "modelVersions": [{"id": ANIMA}, {"id": 1999}]});
    rig.civitai.set(
        "/api/v1/models/2001",
        Route::Body(model.to_string().into_bytes()),
    );
    rig.publish(ANIMA, "Anima", lora_file(1), true);

    // the latest version of the model, named after its title
    let source = format!("{base}/models/2001/sample-lighthouse");
    let (status, lora) = rig.post("/api/loras", &json!({"source": source})).await;
    assert_eq!(status, 201, "{lora}");
    assert_eq!(
        (&lora["name"], &lora["version_id"], &lora["family"]),
        (
            &json!("sample_lighthouse_style"),
            &json!(ANIMA),
            &json!("anima")
        )
    );
    assert_eq!(lora["preview"]["level"], 1, "for all ages");
    // the page asks the desk for the preview, which the desk fetches from Civitai
    let picture = b"\xff\xd8\xff\xe0 a preview".to_vec();
    rig.civitai
        .set("/images/b.jpeg", Route::Body(picture.clone()));
    let url = lora["preview"]["url"].as_str().unwrap();
    assert_eq!(url, format!("/api/loras/{}/preview", lora["id"]));
    let (status, given) = rig.bytes(url).await;
    assert_eq!((status, given), (200, picture));
    assert!(
        lora["insert"]
            .as_str()
            .is_some_and(|insert| insert.starts_with("<lora:sample_lighthouse_style:1>")),
        "written as a completion writes it: {lora}"
    );
    assert_eq!(
        lora["page"],
        format!("{base}/models/2001?modelVersionId={ANIMA}")
    );
    let id = lora["id"].clone();
    let again = json!({"source": format!("{base}/models/2001"), "version": ANIMA});
    let (status, again) = rig.post("/api/loras", &again).await;
    assert_eq!(status, 409, "installed once: {again}");

    // stopped halfway, what came is kept, and so it stays over a restart
    let file = rig.civitai.body(&format!("/files/{ANIMA}"));
    let halfway = rig
        .until(&format!("/api/loras/{id}"), "halfway", |lora| {
            lora["progress"]["done"]
                .as_u64()
                .is_some_and(|done| done > 0)
        })
        .await;
    assert_eq!(halfway["progress"]["total"], file.len());
    let (status, _) = rig
        .post(&format!("/api/loras/{id}/cancel"), &json!({}))
        .await;
    assert_eq!(status, 200);
    rig.lora_in(&id, "stopped").await;
    assert!(rig.part(ANIMA).is_file() && !rig.file(ANIMA).exists());
    rig.restart();
    let (_, listed) = rig.get("/api/loras").await;
    assert_eq!(listed["installs"], true);
    assert_eq!(listed["loras"][0]["state"], "stopped", "{listed}");

    // taken up again, it is the file Civitai tells of
    rig.civitai.release();
    let (status, _) = rig
        .post(&format!("/api/loras/{id}/fetch"), &json!({}))
        .await;
    assert_eq!(status, 200);
    rig.lora_in(&id, "ready").await;
    assert_eq!(std::fs::read(rig.file(ANIMA)).unwrap(), file);
    assert!(!rig.part(ANIMA).exists());
    let agents = rig.civitai.agents();
    assert!(
        agents.iter().all(|agent| agent.contains("Chrome/")),
        "{agents:?}"
    );

    // removed with its file
    assert_eq!(rig.delete(&format!("/api/loras/{id}")).await, 204);
    assert!(!rig.file(ANIMA).exists());
    assert_eq!(rig.get(&format!("/api/loras/{id}")).await.0, 404);
    let read = rig
        .preview("anima-one", "<lora:sample_lighthouse_style>")
        .await;
    assert_eq!(read["items"][0]["problem"], "missing");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lora_is_offered_for_its_family_and_refused_for_another() {
    let rig = Rig::start(true).await;
    rig.publish(ANIMA, "Anima", lora_file(1), false);
    let id = rig.installed(ANIMA, "sample").await;
    let changes = json!({"name": "sea_view", "strength": 0.7});
    let (status, renamed) = rig.patch(&format!("/api/loras/{id}"), &changes).await;
    assert_eq!(
        (status, &renamed["name"], &renamed["strength"]),
        (200, &json!("sea_view"), &json!(0.7))
    );

    let (_, found) = rig.get("/api/tags/suggest?q=sea&model=anima-one").await;
    assert_eq!(
        found["suggestions"][0],
        json!({"kind": "lora", "id": id, "name": "sea_view", "title": "Sample Lighthouse Style",
               "strength": 0.7, "insert": "<lora:sea_view:0.7>, sample lighthouse"})
    );
    let (_, found) = rig.get("/api/tags/suggest?q=sea&model=moss-one").await;
    let kinds: Vec<&Value> = found["suggestions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|found| &found["kind"])
        .collect();
    assert!(!kinds.contains(&&json!("lora")), "{found}");

    // not sent as text
    let read = rig
        .preview("anima-one", "a lighthouse, <lora:sea_view:0.5>")
        .await;
    assert_eq!(read["sent"], "a lighthouse");
    let item = &read["items"][1];
    assert_eq!(
        (&item["kind"], &item["strength"], item.get("problem")),
        (&json!("lora"), &json!(0.5), None)
    );
    let read = rig
        .preview("moss-one", "a lighthouse, <lora:sea_view>")
        .await;
    assert_eq!(read["items"][1]["problem"], "other_family");
    let (status, refused) = rig.gacha("moss-one", "a lighthouse, <lora:sea_view>").await;
    assert_eq!(status, 400);
    let why = refused["error"].as_str().unwrap();
    assert!(why.contains("another family"), "{refused}");
    let (status, refused) = rig.gacha("anima-one", "<lora:nothing_named_so>").await;
    assert_eq!(status, 400);
    let why = refused["error"].as_str().unwrap();
    assert!(why.contains("no LoRA is named so"), "{refused}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lora_is_drawn_with_alike_in_a_draft_and_its_finished_picture() {
    let rig = Rig::start(true).await;
    rig.publish(ANIMA, "Anima", lora_file(1), false);
    rig.installed(ANIMA, "sea_view").await;
    let (status, plain) = rig.gacha("anima-one", "a lighthouse").await;
    assert_eq!(status, 201, "{plain}");
    let (status, gacha) = rig
        .gacha("anima-one", "a lighthouse, <lora:sea_view:0.5>")
        .await;
    assert_eq!(status, 201, "{gacha}");
    assert_eq!(
        gacha["recipe"]["loras"],
        json!([{"name": "sea_view", "file": format!("loras/{}", rig.lora_name(2002)),
                "strength": 0.5}])
    );
    rig.until(&format!("/api/gachas/{}", gacha["id"]), "drawn", |gacha| {
        gacha["candidates"][0]["state"] == "done"
    })
    .await;
    let candidate = &gacha["candidates"][0]["id"];
    let (status, finished) = rig
        .post("/api/finals", &json!({"candidate": candidate}))
        .await;
    assert_eq!(status, 201, "{finished}");
    rig.until(
        &format!("/api/finals/{}", finished["id"]),
        "drawn",
        |picture| picture["state"] == "done",
    )
    .await;
    let graphs: Vec<Value> = rig
        .painter
        .prompts()
        .iter()
        .map(|prompt| rig.painter.graph(prompt))
        .collect();
    let with = vec![(json!(rig.lora_name(2002)), json!(0.5))];
    assert_eq!(
        graphs.iter().map(loras).collect::<Vec<_>>(),
        [Vec::new(), with.clone(), with],
        "the draft and its finished picture alike"
    );
    assert_eq!(graphs[0]["noise"], graphs[1]["noise"], "the same seed");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lora_of_no_family_known_waits_for_the_user_to_choose_one() {
    let rig = Rig::start(true).await;
    rig.publish(UNKNOWN, "SD 1.5", lora_file(2), false);
    let id = rig.installed(UNKNOWN, "Odd").await;
    let (_, lora) = rig.get(&format!("/api/loras/{id}")).await;
    assert_eq!(
        (&lora["name"], &lora["family"]),
        (&json!("odd"), &Value::Null)
    );
    let read = rig.preview("anima-one", "<lora:odd>").await;
    assert_eq!(read["items"][0]["problem"], "undecided");
    let (status, refused) = rig.gacha("anima-one", "a lighthouse, <lora:odd>").await;
    assert_eq!(status, 400);
    assert!(
        refused["error"]
            .as_str()
            .unwrap()
            .contains("family is not known"),
        "{refused}"
    );

    let (status, chosen) = rig
        .patch(&format!("/api/loras/{id}"), &json!({"family": "anima"}))
        .await;
    assert_eq!((status, &chosen["family"]), (200, &json!("anima")));
    assert_eq!(
        rig.preview("anima-one", "<lora:odd>").await["items"][0].get("problem"),
        None
    );
    let (_, listed) = rig.get("/api/loras?family=anima").await;
    assert_eq!(listed["loras"].as_array().unwrap().len(), 1);
    let (status, undecided) = rig
        .patch(&format!("/api/loras/{id}"), &json!({"family": null}))
        .await;
    assert_eq!((status, &undecided["family"]), (200, &Value::Null));
    let (status, _) = rig
        .patch(&format!("/api/loras/{id}"), &json!({"name": "two words"}))
        .await;
    assert_eq!(status, 400);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lora_is_asked_of_civitai_alone_and_its_answers_are_bounded() {
    let rig = Rig::start(true).await;
    // another site, or this machine
    for source in [
        "http://127.0.0.1:9/models/2001".to_owned(),
        "https://evil.example/models/2001".to_owned(),
    ] {
        let (status, refused) = rig.post("/api/loras", &json!({"source": source})).await;
        assert_eq!(status, 400, "{source}: {refused}");
        assert!(
            refused["error"].as_str().unwrap().contains("civitai.com"),
            "{refused}"
        );
    }
    let base = rig.civitai.base.clone();
    // a version whose file is elsewhere
    let mut elsewhere: Value =
        serde_json::from_slice(&version(&base, ANIMA, "Anima", &lora_file(1))).unwrap();
    elsewhere["files"][0]["downloadUrl"] = json!("http://127.0.0.1:9/files/1");
    rig.civitai.set(
        &format!("/api/v1/model-versions/{ANIMA}"),
        Route::Body(elsewhere.to_string().into_bytes()),
    );
    let source = format!("{base}/models/2001?modelVersionId={ANIMA}");
    let (status, refused) = rig.post("/api/loras", &json!({"source": source})).await;
    assert_eq!(status, 400, "{refused}");
    assert!(
        refused["error"].as_str().unwrap().contains("Civitai"),
        "{refused}"
    );
    // an answer larger than any version is told of
    rig.civitai.set(
        &format!("/api/v1/model-versions/{ANIMA}"),
        Route::Body(vec![b' '; 9 << 20]),
    );
    let (status, refused) = rig.post("/api/loras", &json!({"source": source})).await;
    assert_ne!(status, 201, "{refused}");
    assert!(
        refused["error"].as_str().unwrap().contains("MiB"),
        "{refused}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_a_models_folder_no_lora_is_installed_and_the_key_is_never_told() {
    let rig = Rig::start(false).await;
    let (status, refused) = rig.post("/api/loras", &json!({"source": "2001"})).await;
    assert_eq!(status, 409);
    assert!(
        refused["error"]
            .as_str()
            .unwrap()
            .contains("comfyui_models"),
        "{refused}"
    );
    let (_, listed) = rig.get("/api/loras").await;
    assert_eq!(listed, json!({"installs": false, "loras": []}));
    let (status, _) = rig.gacha("anima-one", "a lighthouse").await;
    assert_eq!(status, 201, "the rest of the desk goes on");

    assert_eq!(rig.get("/api/civitai").await, (200, json!({"key": false})));
    assert_eq!(
        rig.put("/api/civitai/key", &json!({"key": KEY})).await.0,
        204
    );
    assert_eq!(rig.get("/api/civitai").await, (200, json!({"key": true})));
    let (status, refused) = rig
        .put("/api/civitai/key", &json!({"key": KEY, "other": 1}))
        .await;
    assert_eq!(status, 400);
    assert!(!refused.to_string().contains(KEY));
    assert_eq!(rig.delete("/api/civitai/key").await, 204);
    assert_eq!(rig.get("/api/civitai").await, (200, json!({"key": false})));
    let log = std::fs::read_to_string(rig.home.path().join("server.log")).unwrap();
    assert!(!log.contains(KEY), "the key is not logged");
}

type RecordedRequests = std::sync::Arc<std::sync::Mutex<Vec<(String, Option<String>)>>>;

struct SearchStub {
    base: String,
    response: std::sync::Arc<std::sync::Mutex<(u16, Vec<u8>)>>,
    files: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, Vec<u8>>>>,
    redirects: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>,
    requests: RecordedRequests,
}

impl SearchStub {
    fn start() -> Self {
        use std::io::{BufRead as _, BufReader, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind stub");
        let base = format!("http://{}", listener.local_addr().expect("stub addr"));
        let response = std::sync::Arc::new(std::sync::Mutex::new((200u16, Vec::new())));
        let files = std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::<
            String,
            Vec<u8>,
        >::new()));
        let redirects = std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashMap::<
            String,
            String,
        >::new()));
        let requests: RecordedRequests = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let (resp_ref, files_ref, redirects_ref, reqs_ref) = (
            std::sync::Arc::clone(&response),
            std::sync::Arc::clone(&files),
            std::sync::Arc::clone(&redirects),
            std::sync::Arc::clone(&requests),
        );
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream.try_clone().expect("clone stream"));
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() {
                    continue;
                }
                let path = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let mut auth = None;
                loop {
                    let mut header = String::new();
                    if reader.read_line(&mut header).is_err() || header.trim().is_empty() {
                        break;
                    }
                    if let Some((name, value)) = header.split_once(':')
                        && name.eq_ignore_ascii_case("authorization")
                    {
                        auth = Some(value.trim().to_owned());
                    }
                }
                reqs_ref
                    .lock()
                    .expect("requests")
                    .push((path.clone(), auth));
                if let Some(target) = redirects_ref.lock().expect("redirects").get(&path).cloned() {
                    let head = format!(
                        "HTTP/1.1 302 Found\r\nLocation: {target}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    );
                    let _ = stream.write_all(head.as_bytes());
                    continue;
                }
                let (status, body) = if path.starts_with("/api/v1/models") {
                    resp_ref.lock().expect("response").clone()
                } else if let Some(bytes) = files_ref.lock().expect("files").get(&path).cloned() {
                    (200, bytes)
                } else {
                    (404, Vec::new())
                };
                let head = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        Self {
            base,
            response,
            files,
            redirects,
            requests,
        }
    }

    fn set_models(&self, status: u16, body: Vec<u8>) {
        *self.response.lock().expect("response") = (status, body);
    }

    fn set_file(&self, path: &str, body: Vec<u8>) {
        self.files
            .lock()
            .expect("files")
            .insert(path.to_owned(), body);
    }

    fn set_redirect(&self, path: &str, location: &str) {
        self.redirects
            .lock()
            .expect("redirects")
            .insert(path.to_owned(), location.to_owned());
    }

    fn requests(&self) -> Vec<(String, Option<String>)> {
        self.requests.lock().expect("requests").clone()
    }
}

const SAMPLE_SEARCH_SHA256: &str =
    "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn sample_search_answer(base: &str) -> Vec<u8> {
    json!({
        "items": [{
            "id": 2001,
            "name": "Sample Lighthouse Style",
            "type": "LORA",
            "creator": {"username": "keeper"},
            "stats": {"downloadCount": 9001},
            "modelVersions": [
                {
                    "id": ANIMA, "name": "v1", "baseModel": "Anima",
                    "trainedWords": ["sample lighthouse"],
                    "files": [{
                        "name": "sample.safetensors", "type": "Model", "primary": true,
                        "sizeKB": 64.0, "metadata": {"format": "SafeTensor"},
                        "hashes": {"SHA256": SAMPLE_SEARCH_SHA256},
                        "downloadUrl": format!("{base}/files/{ANIMA}")
                    }],
                    "images": [
                        {"url": format!("{base}/images/nsfw.png"), "nsfwLevel": 4},
                        {"url": format!("{base}/images/safe.png"), "nsfwLevel": 1}
                    ]
                },
                {
                    "id": 2999, "name": "v2", "baseModel": "Illustrious",
                    "trainedWords": ["bright lighthouse"],
                    "files": [{
                        "name": "sample2.safetensors", "type": "Model", "primary": true,
                        "sizeKB": 128.0, "metadata": {"format": "SafeTensor"},
                        "hashes": {"SHA256": SAMPLE_SEARCH_SHA256},
                        "downloadUrl": format!("{base}/files/2999")
                    }],
                    "images": []
                }
            ]
        }],
        "metadata": {"nextCursor": "next-page-token"}
    })
    .to_string()
    .into_bytes()
}

fn search_query_path(base: &str) -> String {
    let url = reqwest::Url::parse_with_params(
        "http://desk/api/loras/search",
        &[
            ("site", base),
            ("q", "lighthouse"),
            ("base_model", "Illustrious"),
            ("sort", "Newest"),
            ("limit", "10"),
        ],
    )
    .expect("valid search url");
    format!("{}?{}", url.path(), url.query().expect("query"))
}

fn start_with_stub(stub: &SearchStub) -> (tempfile::TempDir, Server, reqwest::Client) {
    let home = tempfile::tempdir().expect("home dir");
    std::fs::write(home.path().join("catalog.yaml"), catalog()).expect("catalog");
    std::fs::write(
        home.path().join("config.yaml"),
        "comfyui: http://127.0.0.1:1\ncatalogs: [catalog.yaml]\nmanage_models: false\ncomfyui_models: models\n",
    )
    .expect("config");
    let settings = home.path().join("config.yaml");
    let base = stub.base.clone();
    let server = Server::start(home.path(), |command| {
        command
            .arg("--config")
            .arg(&settings)
            .env("IMAGE_DESK_CIVITAI_STAND_IN", &base);
    });
    (home, server, reqwest::Client::new())
}

async fn assert_preview_proxy(
    http: &reqwest::Client,
    server: &Server,
    base: &str,
    preview_url: &str,
    png: &[u8],
) {
    assert!(
        preview_url.starts_with("/api/loras/search/preview?url="),
        "preview url should use proxy: {preview_url}"
    );
    let resp = http.get(server.url(preview_url)).send().await.expect("img");
    assert_eq!(resp.status().as_u16(), 200, "preview proxy status");
    assert_eq!(
        resp.headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok()),
        Some("image/png"),
        "preview content-type"
    );
    assert_eq!(
        resp.headers()
            .get(reqwest::header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("private, max-age=3600"),
        "preview cache-control"
    );
    assert_eq!(
        resp.bytes().await.expect("bytes").as_ref(),
        png,
        "preview bytes"
    );

    for bad_host in [
        "https://evil.example/a.png",
        "https://user@image.civitai.com/a.png",
        "https://:secret@image.civitai.com/a.png",
        "https://:@image.civitai.com/a.png",
    ] {
        let u = reqwest::Url::parse_with_params(
            "http://desk/api/loras/search/preview",
            &[("url", bad_host)],
        )
        .expect("url");
        let resp = http
            .get(server.url(&format!("{}?{}", u.path(), u.query().expect("q"))))
            .send()
            .await
            .expect("send");
        assert_eq!(resp.status().as_u16(), 400, "{bad_host}");
        let body: Value = resp.json().await.expect("error json");
        let msg = body["error"].as_str().expect("error string");
        assert!(msg.contains("許可されていない"), "{bad_host}: {msg}");
    }
    let bad_img = reqwest::Url::parse_with_params(
        "http://desk/api/loras/search/preview",
        &[("url", format!("{base}/images/bad.txt"))],
    )
    .expect("url");
    let resp = http
        .get(server.url(&format!(
            "{}?{}",
            bad_img.path(),
            bad_img.query().expect("q")
        )))
        .send()
        .await
        .expect("send");
    assert_eq!(
        resp.status().as_u16(),
        502,
        "non-image preview should return 502"
    );
    let body: Value = resp.json().await.expect("bad img error json");
    let msg = body["error"].as_str().expect("error string");
    assert!(!msg.contains("Failed("), "{msg}");
    assert!(msg.contains("プレビュー画像"), "{msg}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn search_queries_civitai_and_proxies_preview() {
    let stub = SearchStub::start();
    let base = stub.base.clone();
    let bytes = lora_file(1);
    stub.set_file(
        &format!("/api/v1/model-versions/{ANIMA}"),
        version(&base, ANIMA, "Anima", &bytes),
    );
    stub.set_file(&format!("/files/{ANIMA}"), bytes);
    stub.set_models(200, sample_search_answer(&base));
    let png = b"\x89PNG\r\n\x1a\nfake-png-bytes".to_vec();
    stub.set_file("/images/safe.png", png.clone());
    stub.set_file("/images/bad.txt", b"not an image".to_vec());

    let (_home, server, http) = start_with_stub(&stub);
    let put = http
        .put(server.url("/api/civitai/key"))
        .json(&json!({"key": KEY}))
        .send()
        .await
        .expect("put key");
    assert_eq!(put.status().as_u16(), 204);
    let add = http
        .post(server.url("/api/loras"))
        .json(&json!({"source": format!("{base}/models/2001?modelVersionId={ANIMA}"), "name": "sea_view"}))
        .send()
        .await
        .expect("add lora");
    assert_eq!(add.status().as_u16(), 201);

    let resp = http
        .get(server.url(&search_query_path(&base)))
        .send()
        .await
        .expect("search");
    assert_eq!(resp.status().as_u16(), 200);
    let found: Value = resp.json().await.expect("json");
    assert_eq!(found["has_key"], true);
    assert_eq!(found["next_cursor"], "next-page-token");
    assert_eq!(found["items"][0]["model_id"], 2001);
    assert_eq!(found["items"][0]["creator"], "keeper");
    assert_eq!(found["items"][0]["downloads"], 9001);
    assert!(
        found["items"][0]["versions"][0]["installed_state"].is_string(),
        "{found}"
    );
    assert_eq!(
        found["items"][0]["versions"][1]["installed_state"],
        Value::Null
    );
    assert_eq!(found["items"][0]["versions"][1]["family"], "sdxl");

    let (req_path, req_auth) = stub
        .requests()
        .into_iter()
        .rev()
        .find(|(path, _)| path.starts_with("/api/v1/models?"))
        .expect("search request recorded");
    for expected in [
        "types=LORA",
        "limit=10",
        "sort=Newest",
        "nsfw=false",
        "query=lighthouse",
        "baseModels=Illustrious",
    ] {
        assert!(req_path.contains(expected), "{req_path}");
    }
    assert_eq!(req_auth, None, "key must not be sent to non-civitai origin");

    let preview_url = found["items"][0]["versions"][0]["preview"]
        .as_str()
        .expect("preview proxy url");
    assert_preview_proxy(&http, &server, &base, preview_url, &png).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn search_maps_upstream_errors_and_rejects_bad_queries() {
    let stub = SearchStub::start();
    let (_home, server, http) = start_with_stub(&stub);
    let search_path = search_query_path(&stub.base);

    for bad in [
        "/api/loras/search?site=evil.example",
        "/api/loras/search?limit=51",
        "/api/loras/search?sort=Bogus",
    ] {
        let code = http
            .get(server.url(bad))
            .send()
            .await
            .expect("send")
            .status()
            .as_u16();
        assert_eq!(code, 400, "{bad}");
    }

    for code in [401u16, 403] {
        stub.set_models(code, Vec::new());
        let resp = http
            .get(server.url(&search_path))
            .send()
            .await
            .expect("send");
        assert_eq!(resp.status().as_u16(), code);
        let body: Value = resp.json().await.expect("json");
        assert_eq!(body["needs_key"], true, "{body}");
    }
    stub.set_models(429, Vec::new());
    assert_eq!(
        http.get(server.url(&search_path))
            .send()
            .await
            .expect("send")
            .status()
            .as_u16(),
        429
    );

    stub.set_models(500, Vec::new());
    assert_eq!(
        http.get(server.url(&search_path))
            .send()
            .await
            .expect("send")
            .status()
            .as_u16(),
        502
    );

    stub.set_models(200, b"not-json".to_vec());
    let resp = http
        .get(server.url(&search_path))
        .send()
        .await
        .expect("send");
    assert_eq!(resp.status().as_u16(), 502);
    let body: Value = resp.json().await.expect("json");
    let msg = body["error"].as_str().expect("error string");
    assert!(!msg.contains("Failed("), "{msg}");
}

/// Starts an internal listener that counts any request reaching it.
fn start_internal_trap() -> (
    std::net::SocketAddr,
    std::sync::Arc<std::sync::atomic::AtomicUsize>,
) {
    use std::io::Write as _;
    use std::sync::atomic::{AtomicUsize, Ordering};

    let internal = std::net::TcpListener::bind("127.0.0.1:0").expect("bind internal");
    let internal_addr = internal.local_addr().expect("internal addr");
    let hits = std::sync::Arc::new(AtomicUsize::new(0));
    let hits_ref = std::sync::Arc::clone(&hits);
    std::thread::spawn(move || {
        for mut stream in internal.incoming().flatten() {
            hits_ref.fetch_add(1, Ordering::SeqCst);
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\n\x89PNG\r\n\x1a\nno",
            );
        }
    });
    (internal_addr, hits)
}

/// Search answer with `null` fields, missing non-primary file fields, and a version missing SHA-256.
fn null_heavy_search_answer(base: &str) -> Vec<u8> {
    json!({
        "items": [{
            "id": 3001,
            "name": "Resilient LoRA",
            "type": "LORA",
            "creator": null,
            "stats": {"downloadCount": null},
            "modelVersions": [
                {
                    "id": 4001,
                    "name": "missing-sha",
                    "baseModel": "Illustrious",
                    "trainedWords": null,
                    "files": [{
                        "name": "nohash.safetensors",
                        "type": "Model",
                        "primary": true,
                        "sizeKB": 32.0,
                        "metadata": {"format": "SafeTensor"},
                        "hashes": null,
                        "downloadUrl": format!("{base}/files/4001")
                    }],
                    "images": null
                },
                {
                    "id": 4002,
                    "name": "v2-valid",
                    "baseModel": "Illustrious",
                    "trainedWords": null,
                    "files": [
                        {
                            "type": "Training Data",
                            "primary": null,
                            "metadata": null,
                            "hashes": null
                        },
                        {
                            "name": "good.safetensors",
                            "type": "Model",
                            "primary": true,
                            "sizeKB": 64.0,
                            "metadata": {"format": "SafeTensor"},
                            "hashes": {"SHA256": SAMPLE_SEARCH_SHA256},
                            "downloadUrl": format!("{base}/files/4002")
                        }
                    ],
                    "images": [
                        {"url": format!("{base}/images/same-hop"), "nsfwLevel": 1}
                    ]
                }
            ]
        }],
        "metadata": null
    })
    .to_string()
    .into_bytes()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn preview_proxy_blocks_redirects_to_disallowed_hosts_and_search_survives_null_payloads() {
    use std::sync::atomic::Ordering;

    let (internal_addr, internal_hits) = start_internal_trap();
    let stub = SearchStub::start();
    let base = stub.base.clone();
    let png = b"\x89PNG\r\n\x1a\nredirected-ok".to_vec();
    stub.set_file("/images/safe.png", png.clone());
    stub.set_redirect("/images/same-hop", "/images/safe.png");
    stub.set_redirect(
        "/images/ssrf-hop",
        &format!("http://{internal_addr}/secret.png"),
    );
    stub.set_models(200, null_heavy_search_answer(&base));

    let (_home, server, http) = start_with_stub(&stub);

    let resp = http
        .get(server.url(&search_query_path(&base)))
        .send()
        .await
        .expect("search");
    assert_eq!(resp.status().as_u16(), 200);
    let found: Value = resp.json().await.expect("json");
    let versions = found["items"][0]["versions"].as_array().expect("versions");
    assert_eq!(
        versions.len(),
        1,
        "version missing SHA-256 must be filtered"
    );
    assert_eq!(versions[0]["version_id"], 4002);

    // Same-origin redirect succeeds through the preview proxy.
    let preview_url = versions[0]["preview"].as_str().expect("preview url");
    let ok = http
        .get(server.url(preview_url))
        .send()
        .await
        .expect("same-hop preview");
    assert_eq!(ok.status().as_u16(), 200);
    assert_eq!(ok.bytes().await.expect("bytes").as_ref(), png.as_slice());

    // Redirect to a disallowed host is blocked with 502 and never reaches internal_addr.
    let ssrf = reqwest::Url::parse_with_params(
        "http://desk/api/loras/search/preview",
        &[("url", format!("{base}/images/ssrf-hop"))],
    )
    .expect("url");
    let blocked = http
        .get(server.url(&format!("{}?{}", ssrf.path(), ssrf.query().expect("q"))))
        .send()
        .await
        .expect("ssrf preview");
    assert_eq!(blocked.status().as_u16(), 502);
    let body: Value = blocked.json().await.expect("json");
    assert_eq!(body["error"], "プレビュー画像の取得に失敗しました。");

    // Installed LoRA preview (/api/loras/{id}/preview) also blocks disallowed redirect targets.
    let bytes = lora_file(2);
    stub.set_file(
        &format!("/api/v1/model-versions/{ANIMA}"),
        version(&base, ANIMA, "Anima", &bytes),
    );
    stub.set_file(&format!("/files/{ANIMA}"), bytes);
    stub.set_redirect(
        "/images/b.jpeg",
        &format!("http://{internal_addr}/secret.png"),
    );
    let added = http
        .post(server.url("/api/loras"))
        .json(&json!({"source": format!("{base}/models/2001?modelVersionId={ANIMA}")}))
        .send()
        .await
        .expect("add lora");
    assert_eq!(added.status().as_u16(), 201);
    let added: Value = added.json().await.expect("added json");
    let lora_preview = added["preview"]["url"].as_str().expect("lora preview url");
    let blocked_lora = http
        .get(server.url(lora_preview))
        .send()
        .await
        .expect("lora preview");
    assert_eq!(blocked_lora.status().as_u16(), 500);

    assert_eq!(
        internal_hits.load(Ordering::SeqCst),
        0,
        "redirect target must not be contacted"
    );
}
