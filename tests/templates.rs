//! The templates of edits, the flows of templates and their runs, and an edit asked of several
//! models at once, of the binary drawing with a stand-in for ComfyUI.
use serde_json::{Value, json};

use listing::Listed;
use painter::{Asked, Painter, World};
use server::Server;

#[path = "support/listing.rs"]
mod listing;
#[path = "support/painter.rs"]
mod painter;
#[path = "support/painter_held.rs"]
mod painter_held;
#[path = "support/server.rs"]
mod server;

const SUM: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// A model that draws gachas, two that edit pictures, and a tool of each kind.
fn catalog() -> String {
    let file = |role: &str| {
        format!("{{url: https://example.com/f, sha256: {SUM}, size: 1, role: {role}}}")
    };
    format!(
        "\
files:
  diffusion_models/anima-one.safetensors: {model}
  diffusion_models/edit-one.safetensors: {model}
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
    ("CLIPLoader", "clip_name", &["te.safetensors"]),
    ("VAELoader", "vae_name", &["vae.safetensors"]),
    ("KandinskySRModelLoader", "model_name", &["sr.safetensors"]),
    ("KandinskySRUpscale", "image", &[]),
    ("BEN3RemoveBackground", "model_name", &["sample-ben3.pth"]),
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
    home: tempfile::TempDir,
    painter: Painter,
    server: Option<Server>,
    http: reqwest::Client,
}

impl Rig {
    /// The binary with the stand-in, which holds each prompt until it is let through when
    /// `held`.
    async fn start(held: bool) -> Self {
        let painter = Painter::start(LISTS, held).await;
        let home = tempfile::tempdir().expect("a home for the binary");
        std::fs::write(home.path().join("catalog.yaml"), catalog()).expect("the catalog");
        std::fs::write(
            home.path().join("config.yaml"),
            format!(
                "comfyui: {}\ncatalogs: [catalog.yaml]\nmanage_models: false\n",
                painter.address
            ),
        )
        .expect("the settings");
        let mut rig = Self {
            home,
            painter,
            server: None,
            http: reqwest::Client::new(),
        };
        rig.restart();
        rig
    }

    /// Ends the binary as a crash would, if it runs, and starts it again.
    fn restart(&mut self) {
        self.server = None;
        let settings = self.home.path().join("config.yaml");
        self.server = Some(Server::start(self.home.path(), |command| {
            command.arg("--config").arg(&settings);
        }));
    }

    fn url(&self, path: &str) -> String {
        self.server.as_ref().expect("the binary runs").url(path)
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

    async fn put(&self, path: &str, body: &Value) -> (u16, Value) {
        self.answer(self.http.put(self.url(path)).json(body)).await
    }

    async fn delete(&self, path: &str) -> (u16, Value) {
        self.answer(self.http.delete(self.url(path))).await
    }

    /// Brings a picture of `width` by `height` onto the shelf, and answers with its id.
    async fn brought(&self, width: u32, height: u32) -> Value {
        let url = self.url("/api/imports?name=sea.png");
        let (status, brought) = self
            .answer(
                self.http
                    .post(url)
                    .header("content-type", "image/png")
                    .body(png(width, height)),
            )
            .await;
        assert_eq!(status, 201, "{brought}");
        brought["id"].clone()
    }

    /// Keeps a template of `given`, and answers with its id.
    async fn template(&self, given: &Value) -> Value {
        let (status, kept) = self.post("/api/templates", given).await;
        assert_eq!(status, 201, "{kept}");
        kept["id"].clone()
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

    /// Edit `id` once all its pictures are drawn.
    async fn made(&self, id: &Value) -> Value {
        self.until(&format!("/api/edits/{id}"), "made", |edit| {
            edit["finals"]
                .as_array()
                .is_some_and(|all| all.iter().all(|made| made["state"] == "done"))
        })
        .await
    }

    /// Waits until `holds` of the stand-in, [`server::PATIENCE`] at most.
    async fn painter_until(&self, what: &str, holds: impl Fn(&World) -> bool) {
        let deadline = std::time::Instant::now() + server::PATIENCE;
        while !holds(&self.painter.world()) {
            assert!(
                std::time::Instant::now() < deadline,
                "the stand-in never came to: {what}"
            );
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
    }

    /// How many prompts the stand-in was given.
    fn given(&self) -> usize {
        self.painter
            .world()
            .asked
            .iter()
            .filter(|asked| matches!(asked, Asked::Prompt(_)))
            .count()
    }

    /// Has the stand-in make each prompt as soon as it is its turn (`held` false), or wait for
    /// it to be let through.
    fn held(&self, held: bool) {
        let mut world = self.painter.world();
        world.held = held;
        world.passes = 0;
    }

    /// Run `id` once it is `state`.
    async fn run_in(&self, id: &Value, state: &str) -> Value {
        self.until(&format!("/api/runs/{id}"), state, |run| {
            run["state"] == state
        })
        .await
    }
}

/// The states of the steps of `run`.
fn steps(run: &Value) -> Vec<&str> {
    run["steps"]
        .as_array()
        .expect("steps")
        .iter()
        .map(|step| step["state"].as_str().expect("a state"))
        .collect()
}

/// A template of `editor-p` with `reference`, which makes two pictures.
fn night(reference: &Value) -> Value {
    json!({"name": "night", "reading": "よる", "model": "editor-p",
           "prompt": "make <Picture 1> a night scene in the colours of <Picture 2>",
           "references": [reference], "count": 2})
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_template_is_kept_refused_when_it_will_not_do_and_holds_its_references() {
    let rig = Rig::start(false).await;
    let reference = rig.brought(32, 32).await;
    let night = night(&reference);
    let id = rig.template(&night).await;
    let (_, kept) = rig.get(&format!("/api/templates/{id}")).await;
    assert_eq!(
        (
            &kept["name"],
            &kept["reading"],
            &kept["references"],
            &kept["count"],
            &kept["tool"]
        ),
        (
            &json!("night"),
            &json!("よる"),
            &json!([reference]),
            &json!(2),
            &Value::Null
        )
    );
    for (given, status) in [
        (night.clone(), 409),
        (json!({"name": "none"}), 400),
        (
            json!({"name": "drafts", "model": "anima-one", "prompt": "x"}),
            400,
        ),
        (
            json!({"name": "gone", "model": "editor-p", "prompt": "x", "references": [987_654]}),
            404,
        ),
        (
            json!({"name": "both", "model": "editor-p", "tool": "cutout", "prompt": "x"}),
            400,
        ),
    ] {
        let (answered, told) = rig.post("/api/templates", &given).await;
        assert_eq!(answered, status, "{given}: {told}");
    }
    // its reference stays on the shelf while it takes it
    let (status, told) = rig.delete(&format!("/api/finals/{reference}")).await;
    assert_eq!(status, 409, "{told}");
    assert!(told["error"].as_str().unwrap().contains("night"), "{told}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_template_is_applied_to_a_picture_changed_and_deleted() {
    let rig = Rig::start(false).await;
    let (picture, reference) = (rig.brought(64, 48).await, rig.brought(32, 32).await);
    let id = rig.template(&night(&reference)).await;
    let (status, edit) = rig
        .post(
            &format!("/api/templates/{id}/apply"),
            &json!({"picture": picture, "seed": 5}),
        )
        .await;
    assert_eq!(status, 201, "{edit}");
    assert_eq!(edit["recipe"]["inputs"], json!([picture, reference]));
    let seeds: Vec<&Value> = edit["finals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| &f["seed"])
        .collect();
    assert_eq!(seeds, [&json!(5), &json!(6)], "as many as it makes");
    rig.made(&edit["id"]).await;

    let cut = rig
        .template(&json!({"name": "cut", "tool": "cutout"}))
        .await;
    let (status, edit) = rig
        .post(
            &format!("/api/templates/{cut}/apply"),
            &json!({"picture": picture}),
        )
        .await;
    assert_eq!(status, 201, "{edit}");
    assert_eq!(
        (&edit["recipe"]["tool"], &edit["recipe"]["model"]),
        (&json!("cutout"), &json!("test-ben3"))
    );
    let (status, _) = rig
        .post(
            &format!("/api/templates/{cut}/apply"),
            &json!({"picture": 987_654}),
        )
        .await;
    assert_eq!(status, 404);
    let (_, listed) = rig.get("/api/templates").await;
    let names: Vec<&Value> = listed["templates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| &t["name"])
        .collect();
    assert_eq!(
        names,
        [&json!("cut"), &json!("night")],
        "the last changed first"
    );

    // changed, it lets its reference go
    let changed = json!({"name": "night", "model": "editor-qwen", "prompt": "make <Picture 1> a night scene"});
    let (status, kept) = rig.put(&format!("/api/templates/{id}"), &changed).await;
    assert_eq!(
        (status, &kept["references"], &kept["model"]),
        (200, &json!([]), &json!("editor-qwen")),
        "{kept}"
    );
    let (status, _) = rig.delete(&format!("/api/finals/{reference}")).await;
    assert_eq!(status, 204);
    let (status, _) = rig.delete(&format!("/api/templates/{id}")).await;
    assert_eq!(status, 204);
    let (status, _) = rig.get(&format!("/api/templates/{id}")).await;
    assert_eq!(status, 404);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_flow_has_each_step_edit_what_the_step_before_made_and_keeps_every_picture() {
    let rig = Rig::start(false).await;
    let picture = rig.brought(64, 48).await;
    let night = rig
        .template(&json!({"name": "night", "model": "editor-p", "prompt": "make <Picture 1> a night scene", "count": 3}))
        .await;
    let cut = rig
        .template(&json!({"name": "cut", "tool": "cutout"}))
        .await;
    let larger = rig
        .template(&json!({"name": "larger", "tool": "upscale"}))
        .await;
    let (status, flow) = rig
        .post(
            "/api/flows",
            &json!({"name": "night, cut, larger", "steps": [night, cut, larger]}),
        )
        .await;
    assert_eq!(status, 201, "{flow}");
    let names: Vec<&Value> = flow["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| &s["name"])
        .collect();
    assert_eq!(names, [&json!("night"), &json!("cut"), &json!("larger")]);
    let (status, told) = rig.delete(&format!("/api/templates/{night}")).await;
    assert_eq!(status, 409, "a template a flow takes stays: {told}");

    let (status, run) = rig
        .post(
            &format!("/api/flows/{}/runs", flow["id"]),
            &json!({"picture": picture, "seed": 9}),
        )
        .await;
    assert_eq!(status, 201, "{run}");
    assert_eq!(steps(&run)[1..], ["pending", "pending"]);
    let run = rig.run_in(&run["id"], "done").await;
    assert_eq!(steps(&run), ["done", "done", "done"]);
    let made: Vec<Value> = run["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["picture"].clone())
        .collect();
    // each step edits what the step before made, one picture each
    for (at, step) in run["steps"].as_array().unwrap().iter().enumerate() {
        let (_, edit) = rig.get(&format!("/api/edits/{}", step["edit"])).await;
        let first = if at == 0 {
            picture.clone()
        } else {
            made[at - 1].clone()
        };
        assert_eq!(edit["recipe"]["inputs"], json!([first]), "step {at}");
        assert_eq!(edit["finals"].as_array().unwrap().len(), 1, "step {at}");
    }
    // the edit puts 64x48 on the grid of its model (64x64), the cutout keeps it, the upscale
    // makes it twice as large
    let (_, last) = rig.get(&format!("/api/finals/{}", made[2])).await;
    assert_eq!(
        (&last["width"], &last["height"]),
        (&json!(128), &json!(128)),
        "{last}"
    );
    let (_, shelf) = rig.get("/api/finals?kind=edit").await;
    assert_eq!(
        shelf["finals"].as_array().unwrap().len(),
        3,
        "every picture stays"
    );
    let (_, runs) = rig.get("/api/runs").await;
    assert_eq!(runs["runs"][0]["id"], run["id"]);
    assert_eq!(runs["runs"][0]["name"], "night, cut, larger");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_record_of_a_run_stays_as_it_ended_and_is_let_go_of_once_it_ended() {
    let rig = Rig::start(false).await;
    let picture = rig.brought(64, 48).await;
    let cut = rig
        .template(&json!({"name": "cut", "tool": "cutout"}))
        .await;
    let (_, flow) = rig
        .post(
            "/api/flows",
            &json!({"name": "cut twice", "steps": [cut, cut]}),
        )
        .await;
    let runs = format!("/api/flows/{}/runs", flow["id"]);
    let (_, run) = rig.post(&runs, &json!({"picture": picture})).await;
    let run = rig.run_in(&run["id"], "done").await;
    // its pictures deleted from the shelf, it is done as it was, and tells them deleted
    for step in run["steps"].as_array().unwrap() {
        let (status, _) = rig
            .delete(&format!("/api/finals/{}", step["picture"]))
            .await;
        assert_eq!(status, 204);
    }
    let (_, after) = rig.get(&format!("/api/runs/{}", run["id"])).await;
    assert_eq!(after["state"], "done");
    assert_eq!(steps(&after), ["done", "done"]);
    for (before, now) in run["steps"]
        .as_array()
        .unwrap()
        .iter()
        .zip(after["steps"].as_array().unwrap())
    {
        assert_eq!(
            (&now["picture"], &now["picture_deleted"]),
            (&before["picture"], &json!(true))
        );
    }
    assert_eq!(
        after["picture_deleted"], false,
        "the picture it began from is there"
    );
    // its record let go of; one still going is not
    let (status, _) = rig.delete(&format!("/api/runs/{}", run["id"])).await;
    assert_eq!(status, 204);
    let (status, _) = rig.get(&format!("/api/runs/{}", run["id"])).await;
    assert_eq!(status, 404);
    rig.held(true);
    let (_, going) = rig.post(&runs, &json!({"picture": picture})).await;
    let (status, refused) = rig.delete(&format!("/api/runs/{}", going["id"])).await;
    assert_eq!(status, 409, "{refused}");
    let (_, cancelled) = rig
        .post(&format!("/api/runs/{}/cancel", going["id"]), &json!({}))
        .await;
    assert_eq!(
        steps(&cancelled),
        ["cancelled", "skipped"],
        "the one never asked for"
    );
    let (status, _) = rig.delete(&format!("/api/runs/{}", going["id"])).await;
    assert_eq!(status, 204);
    let (_, shelf) = rig.get(&format!("/api/finals/{picture}")).await;
    assert_eq!(shelf["id"], picture, "the pictures stay");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_run_goes_on_after_a_restart_and_stops_where_a_step_failed_or_was_cancelled() {
    let mut rig = Rig::start(true).await;
    let picture = rig.brought(64, 48).await;
    let night = rig
        .template(&json!({"name": "night", "model": "editor-p", "prompt": "make <Picture 1> a night scene"}))
        .await;
    let cut = rig
        .template(&json!({"name": "cut", "tool": "cutout"}))
        .await;
    let (_, flow) = rig
        .post(
            "/api/flows",
            &json!({"name": "night and cut", "steps": [night, cut]}),
        )
        .await;
    let runs = format!("/api/flows/{}/runs", flow["id"]);
    let (_, run) = rig
        .post(&runs, &json!({"picture": picture, "seed": 20}))
        .await;
    rig.painter_until("the first step is being made", |world| {
        world.running.is_some()
    })
    .await;
    // the desk stops while the first step is made, and goes on once it is up again
    rig.server = None;
    rig.painter.let_through(1);
    rig.painter_until("the first step is made", |world| world.running.is_none())
        .await;
    rig.restart();
    rig.held(false);
    let done = rig.run_in(&run["id"], "done").await;
    assert_eq!(steps(&done), ["done", "done"]);
    assert_eq!(rig.given(), 2, "each step given once");

    // the second step fails: the run stops there, telling which
    let (_, failing) = rig
        .post(&runs, &json!({"picture": picture, "seed": 30}))
        .await;
    rig.painter.fail(0);
    let failed = rig.run_in(&failing["id"], "failed").await;
    assert_eq!(steps(&failed), ["done", "failed"]);
    assert_eq!(
        failed["error"],
        "step 2 (cut): SamplerCustomAdvanced: CUDA out of memory"
    );

    // cancelled at its first step, the second is never asked for
    rig.held(true);
    let (_, cancelling) = rig
        .post(&runs, &json!({"picture": picture, "seed": 40}))
        .await;
    rig.painter_until("its first step is being made", |world| {
        world.running.is_some()
    })
    .await;
    let given = rig.given();
    let (status, cancelled) = rig
        .post(
            &format!("/api/runs/{}/cancel", cancelling["id"]),
            &json!({}),
        )
        .await;
    assert_eq!(status, 200, "{cancelled}");
    assert_eq!(cancelled["state"], "cancelled");
    assert_eq!(steps(&cancelled), ["cancelled", "skipped"]);
    rig.held(false);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(rig.given(), given, "nothing more was given");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_edit_is_asked_of_several_models_at_once_with_the_same_seeds() {
    let rig = Rig::start(false).await;
    let picture = rig.brought(64, 48).await;
    let asked = json!({"models": ["editor-p", "editor-qwen"], "inputs": [picture],
                       "prompt": "make <Picture 1> a night scene", "count": 2});
    let (status, made) = rig.post("/api/edits/many", &asked).await;
    assert_eq!(status, 201, "{made}");
    let edits = made["edits"].as_array().unwrap();
    let models: Vec<&Value> = edits.iter().map(|edit| &edit["recipe"]["model"]).collect();
    assert_eq!(models, [&json!("editor-p"), &json!("editor-qwen")]);
    let seeds = |edit: &Value| -> Vec<Value> {
        edit["finals"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["seed"].clone())
            .collect()
    };
    assert_eq!(seeds(&edits[0]), seeds(&edits[1]), "the same seeds");
    for edit in edits {
        rig.made(&edit["id"]).await;
    }
    let (_, before) = rig.get("/api/finals?kind=edit").await;
    for (refused, told) in [
        (
            json!({"models": ["editor-p", "anima-one"], "inputs": [picture], "prompt": "x", "count": 1}),
            "gacha",
        ),
        (
            json!({"models": ["editor-p", "editor-p"], "prompt": "x", "count": 1}),
            "twice",
        ),
        (json!({"models": [], "prompt": "x", "count": 1}), "models"),
    ] {
        let (status, answer) = rig.post("/api/edits/many", &refused).await;
        assert_eq!(status, 400, "{refused}: {answer}");
        assert!(answer["error"].as_str().unwrap().contains(told), "{answer}");
    }
    let (_, after) = rig.get("/api/finals?kind=edit").await;
    assert_eq!(after, before, "none was asked for");
}
