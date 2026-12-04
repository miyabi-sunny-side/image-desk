//! The gachas and the finished pictures of the binary, drawn by a stand-in for ComfyUI: the
//! order the jobs are given in, one at a time, cancelling, taking up again after a restart,
//! letting go of the models when the family changes, the pictures it keeps, the prompts it
//! takes out of the history of ComfyUI, and holding the queue over HTTP and MCP.
use serde_json::{Value, json};
use std::path::PathBuf;

use listing::Listed;
use painter::{Asked, Painter};
use server::Server;

#[path = "support/listing.rs"]
mod listing;
#[path = "support/painter.rs"]
mod painter;
#[path = "support/painter_control.rs"]
mod painter_control;
#[path = "support/painter_graphs.rs"]
mod painter_graphs;
#[path = "support/painter_held.rs"]
mod painter_held;
#[path = "support/server.rs"]
mod server;

const SUM: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// Two models of two families that the stand-in has, and one whose model it lacks.
fn catalog() -> String {
    let file = |role: &str| {
        format!("{{url: https://example.com/f, sha256: {SUM}, size: 1, role: {role}}}")
    };
    format!(
        "\
files:
  diffusion_models/anima-one.safetensors: {model}
  diffusion_models/moss-one.safetensors: {model}
  checkpoints/lacking.safetensors: {model}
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
  - id: lacking
    family: sdxl
    name: Lacking
    files: [{{path: checkpoints/lacking.safetensors}}]
    recommended: {{width: 512, height: 512, steps: 8, cfg: 5, sampler: euler, scheduler: normal}}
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
    ("CheckpointLoaderSimple", "ckpt_name", &[]),
];

/// The binary, at home in a directory of its own, drawing with the stand-in.
struct Rig {
    home: tempfile::TempDir,
    painter: Painter,
    server: Option<Server>,
    http: reqwest::Client,
}

impl Rig {
    /// The binary with the stand-in, which holds each prompt until it is let through when
    /// `held`, and has it let go of its models when `manage`.
    async fn start(manage: bool, held: bool) -> Self {
        let painter = Painter::start(LISTS, held).await;
        let home = tempfile::tempdir().expect("a home for the binary");
        std::fs::write(home.path().join("catalog.yaml"), catalog()).expect("the catalog");
        std::fs::write(
            home.path().join("config.yaml"),
            format!(
                "comfyui: {}\ncatalogs: [catalog.yaml]\nmanage_models: {manage}\n",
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

    /// The folder the binary keeps its pictures in.
    fn pictures(&self) -> PathBuf {
        self.home.path().join("state/image-desk/pictures")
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

    async fn delete(&self, path: &str) -> u16 {
        self.answer(self.http.delete(self.url(path))).await.0
    }

    async fn put(&self, path: &str, body: &Value) -> (u16, Value) {
        self.answer(self.http.put(self.url(path)).json(body)).await
    }

    /// Sends `method` of MCP to `/mcp` with `params`, and answers the JSON-RPC answer, taken
    /// from the event stream; a client that has said no hello, as the endpoint keeps no
    /// session.
    async fn mcp(&self, method: &str, params: Value) -> Value {
        let answer = self
            .http
            .post(self.url("/mcp"))
            .header("accept", "application/json, text/event-stream")
            .json(&json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}))
            .send()
            .await
            .expect("the binary answers");
        assert!(answer.status().is_success(), "{method}: {answer:?}");
        let text = answer.text().await.expect("a body");
        let line = text
            .lines()
            .rev()
            .find(|line| line.starts_with("data: {"))
            .unwrap_or_else(|| panic!("no data in {text:?}"));
        serde_json::from_str(&line["data: ".len()..]).expect("JSON-RPC")
    }

    /// What the MCP tool `name` answered, or the text it was refused with.
    async fn tool(&self, name: &str, arguments: Value) -> Result<Value, String> {
        let answer = self
            .mcp("tools/call", json!({"name": name, "arguments": arguments}))
            .await;
        let result = &answer["result"];
        let text = result["content"][0]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("{answer}"));
        if result["isError"] == true {
            Err(text.to_owned())
        } else {
            Ok(serde_json::from_str(text).expect("a standing"))
        }
    }

    /// The status, the type and the bytes of the answer at `path`.
    async fn bytes(&self, path: &str) -> (u16, String, Vec<u8>) {
        let answer = self
            .http
            .get(self.url(path))
            .send()
            .await
            .expect("an answer");
        let status = answer.status().as_u16();
        let kind = answer
            .headers()
            .get("content-type")
            .and_then(|kind| kind.to_str().ok())
            .unwrap_or_default()
            .to_owned();
        (status, kind, answer.bytes().await.expect("a body").to_vec())
    }

    /// Asks for a gacha of `count` candidates of `model`, from `seed`.
    async fn gacha(&self, model: &str, count: u32, seed: u64) -> Value {
        let (status, gacha) = self
            .post(
                "/api/gachas",
                &json!({"model": model, "positive": "a lighthouse on a cliff at dusk", "count": count, "seed": seed}),
            )
            .await;
        assert_eq!(status, 201, "{gacha}");
        gacha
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
        panic!(
            "{path} never came to: {what}; it was {last}; the stand-in was asked {:?}",
            self.painter.asked()
        );
    }

    /// Gacha `id` once every candidate of it is in one of `states`.
    async fn gacha_in(&self, id: &Value, states: &[&str]) -> Value {
        let states: Vec<Value> = states.iter().map(|state| json!(state)).collect();
        self.until(
            &format!("/api/gachas/{id}"),
            "its candidates ended",
            |gacha| {
                gacha["candidates"]
                    .as_array()
                    .is_some_and(|all| all.iter().all(|c| states.contains(&c["state"])))
            },
        )
        .await
    }

    /// Finished picture `id` once it is in `state`.
    async fn final_in(&self, id: &Value, state: &str) -> Value {
        self.until(&format!("/api/finals/{id}"), state, |picture| {
            picture["state"] == state
        })
        .await
    }
}

/// The ids of the candidates of `gacha`, in order.
fn candidates(gacha: &Value) -> Vec<Value> {
    gacha["candidates"]
        .as_array()
        .expect("candidates")
        .iter()
        .map(|candidate| candidate["id"].clone())
        .collect()
}

/// The state of each candidate of `gacha`.
fn states(gacha: &Value) -> Vec<Value> {
    gacha["candidates"]
        .as_array()
        .expect("candidates")
        .iter()
        .map(|candidate| candidate["state"].clone())
        .collect()
}

/// The size of the WebP `bytes`.
fn webp_size(bytes: &[u8]) -> (u32, u32) {
    image_webp::WebPDecoder::new(std::io::Cursor::new(bytes))
        .expect("a WebP")
        .dimensions()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_gacha_is_drawn_one_candidate_at_a_time_with_the_seeds_that_follow_and_kept_as_webp() {
    let rig = Rig::start(true, false).await;
    let asked = rig.gacha("anima-one", 3, 100).await;
    assert_eq!(asked["recipe"]["model"], "anima-one");
    assert_eq!(
        asked["recipe"]["settings"],
        json!({"width": 512, "height": 768, "steps": 8, "cfg": 1.0, "sampler": "euler", "scheduler": "simple"})
    );
    let seeds: Vec<Value> = asked["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|candidate| candidate["seed"].clone())
        .collect();
    assert_eq!(seeds, [100, 101, 102]);
    let gacha = rig.gacha_in(&asked["id"], &["done"]).await;
    assert!(
        gacha["candidates"]
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c["started"].is_i64() && c["finished"].is_i64() && c["error"].is_null()),
        "{gacha}"
    );

    let prompts = rig.painter.prompts();
    let drawn: Vec<u64> = prompts
        .iter()
        .map(|id| {
            rig.painter.graph(id)["noise"]["inputs"]["noise_seed"]
                .as_u64()
                .unwrap()
        })
        .collect();
    assert_eq!(drawn, [100, 101, 102], "in the order of the seeds");
    assert_eq!(rig.painter.most_at_once(), 1, "one at a time");
    let draft = rig.painter.graph(&prompts[0]);
    assert_eq!(draft["cut"]["inputs"]["step"], 4, "half of 8 steps");
    assert_eq!(
        (
            &draft["shrink"]["inputs"]["width"],
            &draft["shrink"]["inputs"]["height"]
        ),
        (&json!(256), &json!(384))
    );

    for id in candidates(&gacha) {
        let (status, kind, bytes) = rig.bytes(&format!("/api/candidates/{id}/picture")).await;
        assert_eq!((status, kind.as_str()), (200, "image/webp"));
        assert_eq!(webp_size(&bytes), (256, 384));
        assert!(rig.pictures().join(format!("{id}.webp")).is_file());
    }
    let (status, queue) = rig.get("/api/queue").await;
    assert_eq!(status, 200);
    assert_eq!(
        (&queue["running"], &queue["waiting"]),
        (&Value::Null, &json!(0))
    );
    assert_eq!(queue["comfyui_error"], Value::Null);
    let (_, listed) = rig.get("/api/gachas").await;
    assert_eq!(listed["gachas"][0]["id"], asked["id"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_queue_answers_at_once_when_it_changed_and_waits_for_a_change_when_it_did_not() {
    let rig = Rig::start(true, true).await;
    let (_, queue) = rig.get("/api/queue").await;
    let revision = queue["revision"].clone();
    let (_, same) = rig
        .get(&format!(
            "/api/queue?after={}",
            revision.as_u64().unwrap() + 1
        ))
        .await;
    assert_eq!(
        same["revision"], revision,
        "another revision is answered at once"
    );
    let started = std::time::Instant::now();
    let path = format!("/api/queue?after={revision}");
    let waiting = rig.get(&path);
    let asking = async {
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        rig.gacha("anima-one", 2, 1).await
    };
    let ((status, changed), _) = tokio::join!(waiting, asking);
    assert_eq!(status, 200);
    assert_ne!(changed["revision"], revision);
    assert!(
        started.elapsed().as_secs() < 5,
        "it answered once the gacha came"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_finished_picture_is_drawn_before_the_drafts_that_wait_as_its_candidate_was() {
    let rig = Rig::start(true, true).await;
    let first = rig.gacha("anima-one", 1, 500).await;
    rig.painter.let_through(1);
    let first = rig.gacha_in(&first["id"], &["done"]).await;
    let candidate = candidates(&first)[0].clone();

    let waiting = rig.gacha("anima-one", 3, 600).await;
    rig.painter
        .until("the first draft is made", |painter| {
            painter.prompts().len() == 2
        })
        .await;
    let (status, finished) = rig
        .post("/api/finals", &json!({"candidate": candidate}))
        .await;
    assert_eq!(status, 201, "{finished}");
    assert_eq!(
        (
            &finished["candidate"],
            &finished["gacha"],
            &finished["seed"]
        ),
        (&candidate, &first["id"], &json!(500))
    );
    let (status, again) = rig
        .post("/api/finals", &json!({"candidate": candidate}))
        .await;
    assert_eq!((status, &again["id"]), (200, &finished["id"]), "asked once");

    rig.painter.release();
    rig.gacha_in(&waiting["id"], &["done"]).await;
    rig.final_in(&finished["id"], "done").await;
    let seeds: Vec<u64> = rig
        .painter
        .prompts()
        .iter()
        .map(|id| {
            rig.painter.graph(id)["noise"]["inputs"]["noise_seed"]
                .as_u64()
                .unwrap()
        })
        .collect();
    assert_eq!(
        seeds,
        [500, 600, 500, 601, 602],
        "the finished picture went before the drafts that waited, not the one being made"
    );
    let prompts = rig.painter.prompts();
    let graph = rig.painter.graph(&prompts[2]);
    assert!(
        graph["cut"].is_null() && graph["shrink"].is_null(),
        "the whole of it: {graph}"
    );
    assert_eq!(graph["sigmas"]["inputs"]["steps"], 8);
    assert_eq!(
        (
            &graph["latent"]["inputs"]["width"],
            &graph["latent"]["inputs"]["height"]
        ),
        (&json!(512), &json!(768))
    );

    let id = &finished["id"];
    let (status, kind, bytes) = rig.bytes(&format!("/api/finals/{id}/picture")).await;
    assert_eq!((status, kind.as_str()), (200, "image/png"));
    assert_eq!(
        Some(bytes),
        rig.painter.picture(&prompts[2]),
        "the PNG as it was made"
    );
    assert!(rig.pictures().join(format!("{id}.png")).is_file());
    let (status, kind, small) = rig.bytes(&format!("/api/finals/{id}/small")).await;
    assert_eq!((status, kind.as_str()), (200, "image/webp"));
    assert_eq!(webp_size(&small), (256, 384), "shrunk as a draft is");
    let (_, finals) = rig.get("/api/finals").await;
    assert_eq!(finals["finals"][0]["id"], *id);
    let (_, first) = rig.get(&format!("/api/gachas/{}", first["id"])).await;
    assert_eq!(
        first["candidates"][0]["final"],
        json!({"id": id, "state": "done"}),
        "the candidate tells its finished picture"
    );
    let (status, _, _) = rig.bytes(&format!("/api/candidates/{id}/picture")).await;
    assert_eq!(status, 404, "a finished picture is no candidate");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_prompts_are_sent_as_the_family_reads_them_to_a_draft_and_its_finished_picture() {
    let rig = Rig::start(false, false).await;
    let written = "(red hair:1.2), a lighthouse (at night)";
    let anima = r"(red hair:1.2), a lighthouse \(at night\)";
    let moss = "red hair, a lighthouse (at night)";
    for (model, sent) in [("anima-one", anima), ("moss-one", moss)] {
        let (status, gacha) = rig
            .post(
                "/api/gachas",
                &json!({"model": model, "positive": written, "negative": "blurry, (text:1.5)", "count": 1, "seed": 7}),
            )
            .await;
        assert_eq!(status, 201, "{gacha}");
        assert_eq!(gacha["recipe"]["positive"], written, "kept as written");
        assert_eq!(gacha["recipe"]["sent"]["positive"], sent);
        let done = rig.gacha_in(&gacha["id"], &["done"]).await;
        let candidate = candidates(&done)[0].clone();
        let (status, finished) = rig
            .post("/api/finals", &json!({"candidate": candidate}))
            .await;
        assert_eq!(status, 201, "{finished}");
        assert_eq!(finished["recipe"]["sent"]["positive"], sent);
        rig.final_in(&finished["id"], "done").await;
    }
    let graphs: Vec<Value> = rig
        .painter
        .prompts()
        .iter()
        .map(|id| rig.painter.graph(id))
        .collect();
    let texts: Vec<&str> = graphs
        .iter()
        .map(|graph| {
            graph["positive"]["inputs"]["text"]
                .as_str()
                .unwrap_or_default()
        })
        .collect();
    assert_eq!(
        texts,
        [anima, anima, moss, moss],
        "a draft and its finished picture alike"
    );
    assert_eq!(
        graphs[2]["negative"]["inputs"]["text"], "blurry, text",
        "no weights for MOSS-Image"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_gacha_asked_for_is_kept_in_the_history_which_outlasts_it() {
    let rig = Rig::start(false, true).await;
    let ask = |positive: &'static str, width: u32| {
        let body = json!({"model": "anima-one", "positive": positive, "negative": "blurry", "width": width, "count": 2, "seed": 11});
        let rig = &rig;
        async move {
            let (status, gacha) = rig.post("/api/gachas", &body).await;
            assert_eq!(status, 201, "{gacha}");
            gacha
        }
    };
    let first = ask("a lighthouse, cliff", 512).await;
    // in the history as it is asked for, before anything is drawn
    let (status, history) = rig.get("/api/history").await;
    assert_eq!(status, 200, "{history}");
    let entry = &history["history"][0];
    assert_eq!(
        (
            &entry["positive"],
            &entry["negative"],
            &entry["model"],
            &entry["width"],
            &entry["count"],
            &entry["seed"]
        ),
        (
            &json!("a lighthouse, cliff"),
            &json!("blurry"),
            &json!("anima-one"),
            &json!(512),
            &json!(2),
            &json!(11)
        )
    );
    assert_eq!(
        (&entry["gacha"], &entry["picture"]),
        (&first["id"], &Value::Null)
    );
    ask("a stone bridge", 512).await;
    let last = ask("a lighthouse,cliff\n", 768).await;
    let (_, history) = rig.get("/api/history").await;
    let entries = history["history"].as_array().unwrap();
    assert_eq!(entries.len(), 2, "the same prompt once: {history}");
    assert_eq!(
        (
            &entries[0]["positive"],
            &entries[0]["width"],
            &entries[0]["uses"],
            &entries[0]["gacha"]
        ),
        (
            &json!("a lighthouse,cliff\n"),
            &json!(768),
            &json!(2),
            &last["id"]
        )
    );
    let (_, found) = rig.get("/api/history?q=STONE%20bri").await;
    assert_eq!(found["history"].as_array().map(Vec::len), Some(1));
    assert_eq!(found["history"][0]["positive"], "a stone bridge");

    rig.painter.release();
    rig.gacha_in(&last["id"], &["done"]).await;
    let (_, history) = rig.get("/api/history").await;
    let candidate = &candidates(&rig.gacha_in(&last["id"], &["done"]).await)[0];
    assert_eq!(
        history["history"][0]["picture"],
        json!({"kind": "candidate", "id": candidate, "url": format!("/api/candidates/{candidate}/picture")})
    );
    assert_eq!(
        rig.delete(&format!("/api/gachas/{}", last["id"])).await,
        204
    );
    let (_, history) = rig.get("/api/history").await;
    assert_eq!(
        history["history"].as_array().map(Vec::len),
        Some(2),
        "the entry outlasts its gacha"
    );
    assert_eq!(
        (
            &history["history"][0]["gacha"],
            &history["history"][0]["picture"]
        ),
        (&Value::Null, &Value::Null)
    );

    let id = &history["history"][1]["id"];
    assert_eq!(rig.delete(&format!("/api/history/{id}")).await, 204);
    assert_eq!(rig.delete(&format!("/api/history/{id}")).await, 404);
    let (_, history) = rig.get("/api/history").await;
    assert_eq!(history["history"].as_array().map(Vec::len), Some(1));
    let (status, _) = rig.get("/api/history?limit=x").await;
    assert_eq!(status, 400);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn cancelling_stops_the_candidate_being_made_in_comfyui_and_the_others_are_never_given() {
    let rig = Rig::start(true, true).await;
    let gacha = rig.gacha("anima-one", 3, 1).await;
    rig.painter
        .until("the first is being made", |painter| {
            painter.running().is_some()
        })
        .await;
    let prompt = rig.painter.prompts()[0].clone();
    let (status, cancelled) = rig
        .post(&format!("/api/gachas/{}/cancel", gacha["id"]), &json!({}))
        .await;
    assert_eq!(status, 200, "{cancelled}");
    assert_eq!(states(&cancelled), ["cancelled", "cancelled", "cancelled"]);
    rig.painter
        .until("it was interrupted", |painter| {
            painter.asked().contains(&Asked::Interrupt(prompt.clone()))
        })
        .await;
    rig.painter.release();
    let queue = rig
        .until("/api/queue", "nothing is drawn", |queue| {
            queue["running"].is_null()
        })
        .await;
    assert_eq!(queue["waiting"], 0);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(
        rig.painter.prompts(),
        [prompt],
        "the others were never given"
    );
    let (status, kind, _) = rig
        .bytes(&format!(
            "/api/candidates/{}/picture",
            candidates(&gacha)[0]
        ))
        .await;
    assert_eq!((status, kind.as_str()), (404, "application/json"));

    // a finished picture being made, likewise
    let drawn = rig.gacha("anima-one", 1, 9).await;
    let drawn = rig.gacha_in(&drawn["id"], &["done"]).await;
    rig.painter.hold();
    let (_, finished) = rig
        .post("/api/finals", &json!({"candidate": candidates(&drawn)[0]}))
        .await;
    // given and being made: one given but not begun is deleted from the queue instead
    rig.painter
        .until("it is being made", |painter| {
            painter.prompts().len() == 3 && painter.running().is_some()
        })
        .await;
    let prompt = rig.painter.prompts()[2].clone();
    let (status, cancelled) = rig
        .post(
            &format!("/api/finals/{}/cancel", finished["id"]),
            &json!({}),
        )
        .await;
    assert_eq!((status, &cancelled["state"]), (200, &json!("cancelled")));
    rig.painter
        .until("it was interrupted", |painter| {
            painter.asked().contains(&Asked::Interrupt(prompt.clone()))
        })
        .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn after_a_restart_the_job_being_drawn_is_taken_from_comfyui_and_the_rest_drawn() {
    let mut rig = Rig::start(true, true).await;
    let gacha = rig.gacha("anima-one", 3, 40).await;
    rig.painter
        .until("the first is being made", |painter| {
            painter.running().is_some()
        })
        .await;
    rig.server = None;
    // made while the desk was down
    rig.painter.let_through(1);
    rig.painter
        .until("the first is made", |painter| painter.running().is_none())
        .await;
    rig.restart();
    rig.painter.release();
    let gacha = rig.gacha_in(&gacha["id"], &["done"]).await;
    let prompts = rig.painter.prompts();
    assert_eq!(
        prompts.len(),
        3,
        "the first was not given again: {prompts:?}"
    );
    let (status, _, bytes) = rig
        .bytes(&format!(
            "/api/candidates/{}/picture",
            candidates(&gacha)[0]
        ))
        .await;
    assert_eq!(status, 200);
    assert_eq!(webp_size(&bytes), (256, 384));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn after_a_restart_a_job_comfyui_no_longer_knows_of_is_given_again() {
    let mut rig = Rig::start(true, true).await;
    let gacha = rig.gacha("anima-one", 2, 70).await;
    rig.painter
        .until("the first is being made", |painter| {
            painter.running().is_some()
        })
        .await;
    rig.server = None;
    // ComfyUI started again meanwhile
    rig.painter.forget();
    rig.restart();
    rig.painter.release();
    rig.gacha_in(&gacha["id"], &["done"]).await;
    let prompts = rig.painter.prompts();
    assert_eq!(prompts.len(), 3, "{prompts:?}");
    assert_eq!(prompts[0], prompts[1], "given again under its own id");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn comfyui_lets_go_of_its_models_when_the_family_changes_where_the_desk_manages_them() {
    let mut rig = Rig::start(true, false).await;
    let first = rig.gacha("anima-one", 2, 1).await;
    rig.gacha_in(&first["id"], &["done"]).await;
    let other = rig.gacha("moss-one", 1, 1).await;
    rig.gacha_in(&other["id"], &["done"]).await;
    let same = rig.gacha("moss-one", 1, 2).await;
    rig.gacha_in(&same["id"], &["done"]).await;
    // the family last drawn is known after a restart
    rig.restart();
    let again = rig.gacha("moss-one", 1, 3).await;
    rig.gacha_in(&again["id"], &["done"]).await;
    let back = rig.gacha("anima-one", 1, 4).await;
    rig.gacha_in(&back["id"], &["done"]).await;
    let asked: Vec<String> = rig
        .painter
        .asked()
        .iter()
        .map(|asked| match asked {
            Asked::Prompt(id) => {
                let graph = rig.painter.graph(id);
                graph["model"]["inputs"]["unet_name"]
                    .as_str()
                    .unwrap()
                    .to_owned()
            }
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(
        asked,
        [
            "anima-one.safetensors",
            "anima-one.safetensors",
            "Free",
            "moss-one.safetensors",
            "moss-one.safetensors",
            "moss-one.safetensors",
            "Free",
            "anima-one.safetensors",
        ]
    );

    // where a router in front of ComfyUI lets go of them, never
    let rig = Rig::start(false, false).await;
    for (model, seed) in [("anima-one", 1), ("moss-one", 2), ("anima-one", 3)] {
        let gacha = rig.gacha(model, 1, seed).await;
        rig.gacha_in(&gacha["id"], &["done"]).await;
    }
    assert!(
        !rig.painter.asked().contains(&Asked::Free),
        "{:?}",
        rig.painter.asked()
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deleting_a_gacha_takes_its_pictures_and_leaves_its_finished_pictures() {
    let rig = Rig::start(true, false).await;
    let gacha = rig.gacha("anima-one", 2, 1).await;
    let gacha = rig.gacha_in(&gacha["id"], &["done"]).await;
    let ids = candidates(&gacha);
    let (_, finished) = rig.post("/api/finals", &json!({"candidate": ids[1]})).await;
    let finished = rig.final_in(&finished["id"], "done").await;

    assert_eq!(
        rig.delete(&format!("/api/gachas/{}", gacha["id"])).await,
        204
    );
    assert_eq!(
        rig.get(&format!("/api/gachas/{}", gacha["id"])).await.0,
        404
    );
    for id in &ids {
        assert_eq!(
            rig.bytes(&format!("/api/candidates/{id}/picture")).await.0,
            404
        );
        assert!(!rig.pictures().join(format!("{id}.webp")).exists());
    }
    let (_, left) = rig.get(&format!("/api/finals/{}", finished["id"])).await;
    assert_eq!(
        (&left["gacha"], &left["candidate"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(left["recipe"], gacha["recipe"]);
    let picture = format!("/api/finals/{}/picture", finished["id"]);
    assert_eq!(rig.bytes(&picture).await.0, 200);
    // the small one is there without its candidate, and made again from the PNG when lost
    let small = format!("/api/finals/{}/small", finished["id"]);
    let kept = rig.pictures().join(format!("{}.webp", finished["id"]));
    let (status, _, first) = rig.bytes(&small).await;
    assert_eq!(status, 200);
    std::fs::remove_file(&kept).expect("the small picture was kept");
    let (status, kind, again) = rig.bytes(&small).await;
    assert_eq!((status, kind.as_str()), (200, "image/webp"));
    assert_eq!(webp_size(&again), webp_size(&first));
    assert!(kept.is_file(), "made again and kept");

    assert_eq!(
        rig.delete(&format!("/api/finals/{}", finished["id"])).await,
        204
    );
    assert_eq!(rig.bytes(&picture).await.0, 404);
    assert_eq!(rig.bytes(&small).await.0, 404);
    assert!(
        !rig.pictures()
            .join(format!("{}.png", finished["id"]))
            .exists()
    );
    assert!(!kept.exists(), "the small picture goes with it");
    assert_eq!(
        rig.delete(&format!("/api/finals/{}", finished["id"])).await,
        404
    );
    let (_, listed) = rig.get("/api/gachas").await;
    assert_eq!(listed["gachas"], json!([]));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn deleting_a_gacha_being_drawn_stops_it_in_comfyui() {
    let rig = Rig::start(true, true).await;
    let gacha = rig.gacha("anima-one", 2, 1).await;
    rig.painter
        .until("the first is being made", |painter| {
            painter.running().is_some()
        })
        .await;
    let prompt = rig.painter.prompts()[0].clone();
    assert_eq!(
        rig.delete(&format!("/api/gachas/{}", gacha["id"])).await,
        204
    );
    rig.painter
        .until("it was interrupted", |painter| {
            painter.asked().contains(&Asked::Interrupt(prompt.clone()))
        })
        .await;
    rig.painter.release();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(rig.painter.prompts(), [prompt]);
    assert_eq!(
        std::fs::read_dir(rig.pictures()).map_or(0, Iterator::count),
        0
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_candidate_comfyui_fails_tells_why_and_the_others_are_drawn() {
    let rig = Rig::start(true, false).await;
    rig.painter.fail(201);
    let gacha = rig.gacha("anima-one", 3, 200).await;
    let gacha = rig.gacha_in(&gacha["id"], &["done", "failed"]).await;
    assert_eq!(states(&gacha), ["done", "failed", "done"]);
    assert_eq!(
        gacha["candidates"][1]["error"],
        "SamplerCustomAdvanced: CUDA out of memory"
    );
    let (status, refused) = rig
        .post(
            "/api/finals",
            &json!({"candidate": gacha["candidates"][1]["id"]}),
        )
        .await;
    assert_eq!(status, 409, "{refused}");
    assert!(refused["error"].is_string());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn while_comfyui_cannot_be_reached_the_gacha_waits_and_the_queue_says_why() {
    let rig = Rig::start(true, false).await;
    rig.painter.down(true);
    let gacha = rig.gacha("anima-one", 2, 1).await;
    rig.until("/api/queue", "it tells why", |queue| {
        queue["comfyui_error"].is_string()
    })
    .await;
    let (_, now) = rig.get(&format!("/api/gachas/{}", gacha["id"])).await;
    assert!(
        !states(&now).contains(&json!("failed")),
        "nothing fails for it: {now}"
    );
    rig.painter.down(false);
    rig.gacha_in(&gacha["id"], &["done"]).await;
    rig.until("/api/queue", "it is reached again", |queue| {
        queue["comfyui_error"].is_null()
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn what_cannot_be_drawn_is_refused_and_told_why() {
    let rig = Rig::start(true, true).await;
    for (body, status, named) in [
        (
            json!({"model": "lacking", "positive": "a cliff", "count": 1}),
            400,
            "checkpoints/lacking.safetensors",
        ),
        (
            json!({"model": "nothing", "positive": "a cliff", "count": 1}),
            400,
            "nothing",
        ),
        (
            json!({"model": "anima-one", "positive": "a cliff", "count": 0}),
            400,
            "count",
        ),
        (
            json!({"model": "anima-one", "positive": "a cliff", "count": 1, "size": 3}),
            400,
            "size",
        ),
        (json!({"model": "anima-one", "count": 1}), 400, "positive"),
    ] {
        let (got, refused) = rig.post("/api/gachas", &body).await;
        assert_eq!(got, status, "{body}: {refused}");
        let error = refused["error"].as_str().unwrap_or_default();
        assert!(error.contains(named), "{body}: {error}");
    }
    for (path, status) in [
        ("/api/gachas/999", 404),
        ("/api/finals/999", 404),
        ("/api/candidates/999/picture", 404),
        ("/api/finals/999/picture", 404),
        ("/api/gachas/first", 400),
        ("/api/finals?limit=many", 400),
        ("/api/queue?after=-1", 400),
    ] {
        let (got, refused) = rig.get(path).await;
        assert_eq!(got, status, "{path}");
        assert!(refused["error"].is_string(), "{path}: {refused}");
    }
    let (status, _) = rig.post("/api/finals", &json!({"candidate": 999})).await;
    assert_eq!(status, 404);
    let gacha = rig.gacha("anima-one", 1, 1).await;
    let (status, _) = rig
        .post("/api/finals", &json!({"candidate": candidates(&gacha)[0]}))
        .await;
    assert_eq!(status, 409, "not drawn yet");
    rig.painter
        .until("the one gacha that was taken is given", |painter| {
            painter.running().is_some()
        })
        .await;
    assert_eq!(
        rig.painter.prompts().len(),
        1,
        "nothing refused reached ComfyUI"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_prompt_of_a_job_drawn_failed_or_cancelled_is_taken_out_of_the_history_of_comfyui() {
    let rig = Rig::start(false, false).await;
    rig.painter.fail(301);
    let gacha = rig.gacha("anima-one", 2, 300).await;
    rig.gacha_in(&gacha["id"], &["done", "failed"]).await;
    let prompts = rig.painter.prompts();
    assert_eq!(prompts.len(), 2);
    rig.painter
        .until("both are taken out", |painter| {
            prompts
                .iter()
                .all(|prompt| painter.forgotten().contains(prompt))
        })
        .await;
    assert!(prompts.iter().all(|prompt| !rig.painter.remembers(prompt)));

    // one stopped while it is made is taken out once it has ended
    rig.painter.hold();
    let cancelled = rig.gacha("anima-one", 1, 310).await;
    rig.painter
        .until("it is being made", |painter| painter.running().is_some())
        .await;
    let prompt = rig.painter.prompts()[2].clone();
    let (status, _) = rig
        .post(
            &format!("/api/gachas/{}/cancel", cancelled["id"]),
            &json!({}),
        )
        .await;
    assert_eq!(status, 200);
    rig.painter
        .until("the stopped one is taken out", |painter| {
            painter.forgotten().contains(&prompt)
        })
        .await;
    assert!(!rig.painter.remembers(&prompt));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn while_the_queue_is_held_the_job_under_way_ends_no_other_begins_and_the_hold_outlasts_a_restart()
 {
    let mut rig = Rig::start(false, true).await;
    let gacha = rig.gacha("anima-one", 2, 500).await;
    rig.painter
        .until("the first is being made", |painter| {
            painter.running().is_some()
        })
        .await;
    let (status, held) = rig
        .put(
            "/api/hold",
            &json!({"by": "render", "reason": "a batch on the GPU", "minutes": 5}),
        )
        .await;
    assert_eq!(status, 200, "{held}");
    assert_eq!(
        (
            &held["held"],
            &held["making"],
            &held["queued"],
            &held["idle"]
        ),
        (&json!(true), &json!(1), &json!(1), &json!(false)),
        "{held}"
    );
    let holder = &held["holds"][0];
    assert_eq!(
        (&holder["by"], &holder["reason"]),
        (&json!("render"), &json!("a batch on the GPU"))
    );
    assert_eq!(
        holder["until_unix"].as_u64().unwrap() - holder["since_unix"].as_u64().unwrap(),
        300
    );
    let text = held.to_string();
    assert!(!text.contains("lighthouse"), "it names no job: {text}");
    // the page is told who holds it and why
    let (_, queue) = rig.get("/api/queue").await;
    assert_eq!(
        (&queue["held"], &queue["holds"][0]["by"]),
        (&json!(true), &json!("render"))
    );

    // waits until the one under way is drawn, which it is
    let url = rig.url("/api/hold?wait=30");
    let http = rig.http.clone();
    let waiting = tokio::spawn(async move {
        let answer = http.get(url).send().await.expect("an answer");
        answer.json::<Value>().await.expect("a standing")
    });
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!waiting.is_finished(), "not while the first is drawn");
    rig.painter.release();
    let idle = waiting.await.expect("the wait");
    assert_eq!(
        (&idle["idle"], &idle["making"], &idle["queued"]),
        (&json!(true), &json!(0), &json!(1)),
        "{idle}"
    );
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(rig.painter.prompts().len(), 1, "the second is not begun");
    // a new order joins the queue
    let more = rig.gacha("anima-one", 1, 520).await;

    rig.restart();
    let (_, standing) = rig.get("/api/hold").await;
    assert_eq!(
        (&standing["held"], &standing["queued"]),
        (&json!(true), &json!(2)),
        "{standing}"
    );
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert_eq!(rig.painter.prompts().len(), 1, "nor after the restart");

    // one that is not there is lifted as well; the queue goes on once none is left
    let (status, lifted) = rig
        .answer(rig.http.delete(rig.url("/api/hold?by=nobody")))
        .await;
    assert_eq!((status, &lifted["held"]), (200, &json!(true)));
    let (status, lifted) = rig
        .answer(rig.http.delete(rig.url("/api/hold?by=render")))
        .await;
    assert_eq!((status, &lifted["held"]), (200, &json!(false)), "{lifted}");
    rig.gacha_in(&gacha["id"], &["done"]).await;
    rig.gacha_in(&more["id"], &["done"]).await;
    let (_, queue) = rig.get("/api/queue").await;
    assert_eq!(
        (&queue["held"], &queue["holds"]),
        (&json!(false), &json!([]))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_hold_that_will_not_do_is_refused_and_changes_nothing() {
    let rig = Rig::start(false, false).await;
    for (asked, told) in [
        (json!({"by": " ", "reason": "a"}), "by"),
        (json!({"by": "x".repeat(41), "reason": "a"}), "40"),
        (json!({"by": "a", "reason": ""}), "reason"),
        (json!({"by": "a", "reason": "b", "minutes": 0}), "minutes"),
        (json!({"by": "a", "reason": "b", "minutes": 241}), "minutes"),
        (json!({"by": "a", "reason": "b", "more": 1}), "more"),
    ] {
        let (status, refused) = rig.put("/api/hold", &asked).await;
        assert_eq!(status, 400, "{asked}: {refused}");
        assert!(
            refused["error"].as_str().unwrap().contains(told),
            "{refused}"
        );
    }
    let (status, _) = rig.get("/api/hold?wait=soon").await;
    assert_eq!(status, 400);
    let (_, standing) = rig.get("/api/hold").await;
    assert_eq!(standing["held"], false);
    // one held until it is lifted, from the page
    let (status, held) = rig
        .put(
            "/api/hold",
            &json!({"by": "page", "reason": "a look", "minutes": null}),
        )
        .await;
    assert_eq!(
        (status, &held["holds"][0]["until_unix"]),
        (200, &Value::Null)
    );
    let (status, lifted) = rig.answer(rig.http.delete(rig.url("/api/hold"))).await;
    assert_eq!(
        (status, &lifted["held"]),
        (200, &json!(false)),
        "all of them"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_agent_holds_and_lifts_the_queue_over_mcp_as_it_does_that_of_video_desk() {
    let rig = Rig::start(false, false).await;
    let listed = rig.mcp("tools/list", json!({})).await;
    let mut names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|tool| tool["name"].as_str().expect("a name"))
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["queue_hold", "queue_resume", "queue_status"]);

    let held = rig
        .tool(
            "queue_hold",
            json!({"by": "agent", "reason": "a model on the GPU", "minutes": 5, "wait_seconds": 5}),
        )
        .await
        .expect("held");
    assert_eq!(
        (&held["held"], &held["idle"], &held["holds"][0]["by"]),
        (&json!(true), &json!(true), &json!("agent"))
    );
    let (_, standing) = rig.get("/api/hold").await;
    assert_eq!(standing, held, "the same as the API");
    let gacha = rig.gacha("anima-one", 1, 700).await;
    let status = rig
        .tool("queue_status", json!({}))
        .await
        .expect("a standing");
    assert_eq!(status["queued"], 1);
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(rig.painter.prompts().is_empty(), "nothing begun while held");

    // a hold without an end is for the page alone
    let refused = rig
        .tool(
            "queue_hold",
            json!({"by": "agent", "reason": "r", "minutes": null}),
        )
        .await
        .expect_err("refused");
    assert!(refused.contains("minutes"), "{refused}");
    let resumed = rig
        .tool("queue_resume", json!({"by": "agent"}))
        .await
        .expect("resumed");
    assert_eq!(resumed["held"], false);
    rig.gacha_in(&gacha["id"], &["done"]).await;

    // a page of another site cannot reach it
    let refused = rig
        .http
        .post(rig.url("/mcp"))
        .header("origin", "https://elsewhere.example")
        .header("accept", "application/json, text/event-stream")
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {}}))
        .send()
        .await
        .expect("an answer");
    assert_eq!(refused.status().as_u16(), 403);
}
