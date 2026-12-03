//! A stand-in for ComfyUI that draws, on a port of its own: it lists the model files it was
//! given (`GET /object_info/{node}`), takes graphs (`POST /prompt`, under the id of the caller,
//! which has to be a UUID in its canonical form, as ComfyUI 0.47 has it), makes one at a time
//! in the order they came, and keeps what it made in its history (`GET /history/{id}`) and its
//! pictures (`GET /view`). A prompt is "made" into a PNG of the size the graph shows, of a
//! colour of its seed. It answers `GET`/`POST /queue`, `POST /interrupt`, `POST /free` and
//! `GET /system_stats` as ComfyUI does, and notes what it was asked, in order.
//!
//! The test holds the prompt being made until it lets it through, has prompts of a seed fail,
//! forgets prompts as a ComfyUI that started again would, and takes it down and up again.
use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use tokio::net::TcpListener;

use crate::listing::{Listed, object_info};

/// What the stand-in was asked, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// A graph, under its prompt id.
    Prompt(String),
    /// To let go of the models.
    Free,
    /// To interrupt the prompt being made.
    Interrupt(String),
    /// To take a prompt out of the queue.
    Delete(String),
}

const GIB: u64 = 1 << 30;

#[derive(Default)]
struct World {
    lists: Vec<Listed>,
    asked: Vec<Asked>,
    graphs: HashMap<String, Value>,
    pending: VecDeque<String>,
    running: Option<String>,
    history: HashMap<String, Value>,
    pictures: HashMap<String, Vec<u8>>,
    /// Whether the prompt being made waits to be let through.
    held: bool,
    /// How many prompts may still be made while held.
    passes: usize,
    /// Prompts of these seeds fail.
    failing: HashSet<u64>,
    /// Whether it answers nothing but 503.
    down: bool,
    /// The most of the prompts it was given that it held at once, made or waiting.
    most_at_once: usize,
    /// What it has free: more once it let go of its models.
    free_memory: u64,
}

/// The stand-in, serving until the runtime ends.
pub struct Painter {
    pub address: String,
    world: Arc<Mutex<World>>,
}

impl Painter {
    /// Serves `lists`, making each prompt as soon as it is its turn unless `held`.
    pub async fn start(lists: &[Listed], held: bool) -> Self {
        let world = Arc::new(Mutex::new(World {
            lists: lists.to_vec(),
            held,
            free_memory: 4 * GIB,
            ..World::default()
        }));
        let app = Router::new()
            .route("/object_info/{node}", get(listed))
            .route("/prompt", post(prompt))
            .route("/history/{id}", get(history))
            .route("/queue", get(queue).post(take_out))
            .route("/interrupt", post(interrupt))
            .route("/free", post(free))
            .route("/system_stats", get(stats))
            .route("/view", get(view))
            .with_state(world.clone());
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a port for the stand-in");
        let address = listener.local_addr().expect("the stand-in has an address");
        tokio::spawn(async move { axum::serve(listener, app).await });
        tokio::spawn(make(world.clone()));
        Self {
            address: format!("http://{address}"),
            world,
        }
    }

    fn world(&self) -> MutexGuard<'_, World> {
        self.world.lock().expect("the world of the stand-in")
    }

    /// Lets `n` more prompts be made while it is held.
    pub fn let_through(&self, n: usize) {
        self.world().passes += n;
    }

    /// Makes every prompt as soon as it is its turn from now on.
    pub fn release(&self) {
        self.world().held = false;
    }

    /// Has the prompt being made wait to be let through from now on.
    pub fn hold(&self) {
        let mut world = self.world();
        world.held = true;
        world.passes = 0;
    }

    /// Has the prompts of `seed` fail.
    pub fn fail(&self, seed: u64) {
        self.world().failing.insert(seed);
    }

    /// Forgets every prompt, as a ComfyUI that was started again.
    pub fn forget(&self) {
        let mut world = self.world();
        world.pending.clear();
        world.running = None;
        world.history.clear();
    }

    /// Answers nothing but 503 while `down`.
    pub fn down(&self, down: bool) {
        self.world().down = down;
    }

    /// What it was asked, in order.
    pub fn asked(&self) -> Vec<Asked> {
        self.world().asked.clone()
    }

    /// The prompt ids of the graphs it was given, in order.
    pub fn prompts(&self) -> Vec<String> {
        self.asked()
            .into_iter()
            .filter_map(|asked| match asked {
                Asked::Prompt(id) => Some(id),
                _ => None,
            })
            .collect()
    }

    /// The graph it was given under prompt `id`.
    pub fn graph(&self, id: &str) -> Value {
        self.world().graphs.get(id).cloned().expect("such a prompt")
    }

    /// The prompt being made.
    pub fn running(&self) -> Option<String> {
        self.world().running.clone()
    }

    /// The picture it made for prompt `id`.
    pub fn picture(&self, id: &str) -> Option<Vec<u8>> {
        let world = self.world();
        let name = world.history.get(id)?["outputs"]["picture"]["images"][0]["filename"]
            .as_str()?
            .to_owned();
        world.pictures.get(&name).cloned()
    }

    /// The most of the prompts it was given that it held at once.
    pub fn most_at_once(&self) -> usize {
        self.world().most_at_once
    }

    /// Waits until `holds` of it, at most ten seconds.
    pub async fn until(&self, what: &str, holds: impl Fn(&Self) -> bool) {
        for _ in 0..1000 {
            if holds(self) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!(
            "the stand-in never came to: {what}; it was asked {:?}",
            self.asked()
        );
    }
}

/// The seed of `graph`.
fn seed(graph: &Value) -> u64 {
    graph["noise"]["inputs"]["noise_seed"]
        .as_u64()
        .expect("a graph of the desk has a seed")
}

/// The size of the picture `graph` shows: a draft after it was shrunk.
fn size(graph: &Value) -> (u32, u32) {
    let node = if graph["shrink"].is_object() {
        &graph["shrink"]
    } else {
        &graph["latent"]
    };
    let side =
        |name: &str| u32::try_from(node["inputs"][name].as_u64().expect("a side")).expect("a side");
    (side("width"), side("height"))
}

/// A PNG of `width` by `height` in a colour of `seed`.
fn png(width: u32, height: u32, seed: u64) -> Vec<u8> {
    let bytes = seed.to_le_bytes();
    let colour = [
        bytes[0],
        bytes[1].wrapping_add(80),
        bytes[2].wrapping_add(160),
    ];
    let data: Vec<u8> = (0..width * height).flat_map(|_| colour).collect();
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("a PNG header");
    writer.write_image_data(&data).expect("the PNG data");
    writer.finish().expect("a whole PNG");
    out
}

/// Makes the prompts in their turn, as long as the runtime runs.
async fn make(world: Arc<Mutex<World>>) {
    loop {
        tokio::time::sleep(Duration::from_millis(5)).await;
        let mut world = world.lock().expect("the world of the stand-in");
        if world.down {
            continue;
        }
        if world.running.is_none() {
            world.running = world.pending.pop_front();
            continue;
        }
        if world.held {
            if world.passes == 0 {
                continue;
            }
            world.passes -= 1;
        }
        let id = world.running.take().expect("a prompt being made");
        // the model it was made with is held
        world.free_memory = 4 * GIB;
        let graph = world.graphs[&id].clone();
        let seed = seed(&graph);
        let entry = if world.failing.contains(&seed) {
            json!({"status": {"status_str": "error", "completed": false, "messages": [
                ["execution_start", {}],
                ["execution_error", {"node_type": "SamplerCustomAdvanced", "exception_message": "CUDA out of memory"}],
            ]}, "outputs": {}})
        } else {
            let (width, height) = size(&graph);
            let name = format!("ComfyUI_temp_{}_.png", world.pictures.len() + 1);
            world
                .pictures
                .insert(name.clone(), png(width, height, seed));
            json!({"status": {"status_str": "success", "completed": true, "messages": []},
                "outputs": {"picture": {"images": [{"filename": name, "subfolder": "", "type": "temp"}]}}})
        };
        world.history.insert(id, entry);
    }
}

/// 503 while the stand-in is down.
fn unavailable() -> Response {
    (StatusCode::SERVICE_UNAVAILABLE, "down").into_response()
}

async fn listed(State(world): State<Arc<Mutex<World>>>, Path(node): Path<String>) -> Response {
    let world = world.lock().expect("the world of the stand-in");
    if world.down {
        return unavailable();
    }
    Json(object_info(&world.lists, &node)).into_response()
}

/// Whether `id` is a UUID in the one form ComfyUI takes from a caller.
fn canonical(id: &str) -> bool {
    let parts: Vec<&str> = id.split('-').collect();
    parts.iter().map(|part| part.len()).eq([8, 4, 4, 4, 12])
        && parts.iter().all(|part| {
            part.chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
        })
}

async fn prompt(State(world): State<Arc<Mutex<World>>>, Json(body): Json<Value>) -> Response {
    let mut world = world.lock().expect("the world of the stand-in");
    if world.down {
        return unavailable();
    }
    let id = body["prompt_id"].as_str().unwrap_or_default().to_owned();
    if !canonical(&id) {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({"error": {"type": "invalid_prompt_id", "message": "Invalid prompt_id"}})),
        )
            .into_response();
    }
    world.asked.push(Asked::Prompt(id.clone()));
    world.graphs.insert(id.clone(), body["prompt"].clone());
    world.pending.push_back(id.clone());
    let at_once = world.pending.len() + usize::from(world.running.is_some());
    world.most_at_once = world.most_at_once.max(at_once);
    Json(json!({"prompt_id": id, "number": world.asked.len(), "node_errors": {}})).into_response()
}

async fn history(State(world): State<Arc<Mutex<World>>>, Path(id): Path<String>) -> Response {
    let world = world.lock().expect("the world of the stand-in");
    if world.down {
        return unavailable();
    }
    match world.history.get(&id) {
        Some(entry) => Json(json!({ id: entry })).into_response(),
        None => Json(json!({})).into_response(),
    }
}

async fn queue(State(world): State<Arc<Mutex<World>>>) -> Response {
    let world = world.lock().expect("the world of the stand-in");
    if world.down {
        return unavailable();
    }
    let entry = |id: &String| json!([0, id, {}, {}, []]);
    Json(json!({
        "queue_running": world.running.iter().map(entry).collect::<Vec<_>>(),
        "queue_pending": world.pending.iter().map(entry).collect::<Vec<_>>(),
    }))
    .into_response()
}

async fn take_out(State(world): State<Arc<Mutex<World>>>, Json(body): Json<Value>) -> Response {
    let mut world = world.lock().expect("the world of the stand-in");
    if world.down {
        return unavailable();
    }
    for id in body["delete"].as_array().into_iter().flatten() {
        let id = id.as_str().unwrap_or_default().to_owned();
        world.pending.retain(|pending| *pending != id);
        world.asked.push(Asked::Delete(id));
    }
    StatusCode::OK.into_response()
}

async fn interrupt(State(world): State<Arc<Mutex<World>>>, body: Bytes) -> Response {
    let mut world = world.lock().expect("the world of the stand-in");
    if world.down {
        return unavailable();
    }
    let body: Value = serde_json::from_slice(&body).unwrap_or_default();
    let id = body["prompt_id"].as_str().unwrap_or_default().to_owned();
    if world.running.as_ref() == Some(&id) {
        world.running = None;
        world.history.insert(
            id.clone(),
            json!({"status": {"status_str": "error", "completed": false, "messages": [["execution_interrupted", {}]]}, "outputs": {}}),
        );
    }
    world.asked.push(Asked::Interrupt(id));
    StatusCode::OK.into_response()
}

async fn free(State(world): State<Arc<Mutex<World>>>) -> Response {
    let mut world = world.lock().expect("the world of the stand-in");
    if world.down {
        return unavailable();
    }
    world.asked.push(Asked::Free);
    // the models leave at once
    world.free_memory = 12 * GIB;
    StatusCode::OK.into_response()
}

async fn stats(State(world): State<Arc<Mutex<World>>>) -> Response {
    let world = world.lock().expect("the world of the stand-in");
    if world.down {
        return unavailable();
    }
    Json(json!({"system": {"ram_free": world.free_memory}, "devices": [{"name": "cuda:0", "vram_free": 0}]}))
        .into_response()
}

async fn view(
    State(world): State<Arc<Mutex<World>>>,
    Query(query): Query<HashMap<String, String>>,
) -> Response {
    let world = world.lock().expect("the world of the stand-in");
    if world.down {
        return unavailable();
    }
    let name = query.get("filename").cloned().unwrap_or_default();
    match world.pictures.get(&name) {
        Some(bytes) if query.get("type").map(String::as_str) == Some("temp") => {
            ([(header::CONTENT_TYPE, "image/png")], bytes.clone()).into_response()
        }
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}
