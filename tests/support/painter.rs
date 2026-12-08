//! A stand-in for ComfyUI that draws, on a port of its own: it lists the model files it was
//! given (`GET /object_info/{node}`), takes graphs (`POST /prompt`, under the id of the caller,
//! which has to be a UUID in its canonical form, as ComfyUI 0.47 has it), makes one at a time
//! in the order they came, and keeps what it made in its history (`GET /history/{id}`) and its
//! pictures (`GET /view`). A prompt is "made" into a PNG of the size the graph shows, of a
//! colour of its seed; that of a tool into one of the picture it loads, twice as large for an
//! upscale, and its right half transparent for a cutout. It takes the pictures uploaded into its input (`POST /upload/image`) and
//! shows them (`GET /view?type=input`). It answers `GET`/`POST /queue`, `POST /interrupt`,
//! `POST /free` and `GET /system_stats` as ComfyUI does, and notes what it was asked, in order;
//! and takes prompts out of its history (`POST /history` with `delete`), noting those apart.
//!
//! What a test reads of the graphs it was given is in `painter_graphs.rs`; holding the prompt
//! being made until it is let through, and having the prompts of a seed fail, in
//! `painter_held.rs`; what else a test can do and tell of it in `painter_control.rs`.
use axum::{
    Json, Router,
    body::Bytes,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode, header},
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
pub(crate) struct World {
    pub(crate) lists: Vec<Listed>,
    pub(crate) asked: Vec<Asked>,
    pub(crate) graphs: HashMap<String, Value>,
    pub(crate) pending: VecDeque<String>,
    pub(crate) running: Option<String>,
    pub(crate) history: HashMap<String, Value>,
    pub(crate) pictures: HashMap<String, Vec<u8>>,
    /// The pictures uploaded into its input, by their folder and name (`image-desk/a.png`).
    pub(crate) inputs: HashMap<String, Vec<u8>>,
    /// Whether the prompt being made waits to be let through.
    pub(crate) held: bool,
    /// How many prompts may still be made while held.
    pub(crate) passes: usize,
    /// Prompts of these seeds fail.
    pub(crate) failing: HashSet<u64>,
    /// Whether it answers nothing but 503.
    pub(crate) down: bool,
    /// The most of the prompts it was given that it held at once, made or waiting.
    pub(crate) most_at_once: usize,
    /// What it has free: more once it let go of its models.
    pub(crate) free_memory: u64,
    /// The name of the picture each prompt made, by the prompt, kept when the prompt is taken
    /// out of the history.
    pub(crate) made: HashMap<String, String>,
    /// The prompts taken out of its history, in order.
    pub(crate) forgotten: Vec<String>,
    /// The pictures uploaded into its input, in order, each by its folder and name and with
    /// its size in bytes.
    pub(crate) uploads: Vec<(String, usize)>,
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
            .route("/history", post(forget))
            .route("/queue", get(queue).post(take_out))
            .route("/interrupt", post(interrupt))
            .route("/free", post(free))
            .route("/system_stats", get(stats))
            .route("/view", get(view))
            .route("/upload/image", post(upload))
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

    pub(crate) fn world(&self) -> MutexGuard<'_, World> {
        self.world.lock().expect("the world of the stand-in")
    }
}

/// The seed of `graph`: 0 for that of a tool, which has none.
fn seed(graph: &Value) -> u64 {
    if graph.get("load").is_some() {
        return 0;
    }
    graph["noise"]["inputs"]["noise_seed"]
        .as_u64()
        .expect("a graph of the desk has a seed")
}

/// What the graph of a tool makes of the picture it loads, among the `inputs`: its size (twice
/// for an upscale), and whether it is cut out.
fn tooled(graph: &Value, inputs: &HashMap<String, Vec<u8>>) -> Option<((u32, u32), bool)> {
    let name = graph.get("load")?["inputs"]["image"].as_str()?;
    let png = inputs.get(name)?;
    let side = |at: usize| Some(u32::from_be_bytes(png.get(at..at + 4)?.try_into().ok()?));
    let (width, height) = (side(16)?, side(20)?);
    if let Some(up) = graph.get("upscale") {
        let factor = up["inputs"]["upscale_factor"]
            .as_str()
            .and_then(|s| s.parse::<u32>().ok())
            .unwrap_or(2);
        Some(((factor * width, factor * height), false))
    } else {
        graph.get("cutout").map(|node| {
            let transparent = node["inputs"]["background"]
                .as_str()
                .is_none_or(|bg| bg == "transparent");
            ((width, height), transparent)
        })
    }
}

/// The size of the picture `graph` shows: a draft after it was shrunk; that an edit's
/// conditioning tells, or a square of its resolution.
fn size(graph: &Value) -> (u32, u32) {
    let node = ["shrink", "resize", "latent", "condition"]
        .into_iter()
        .map(|id| &graph[id])
        .find(|node| node["inputs"]["width"].is_u64())
        .unwrap_or(&graph["condition"]);
    let side = |name: &str| {
        let length = node["inputs"][name]
            .as_u64()
            .or_else(|| node["inputs"]["resolution"].as_u64())
            .expect("a side");
        u32::try_from(length).expect("a side")
    };
    (side("width"), side("height"))
}

/// The size of the picture an inpaint `graph` stitches its drawing back into, or an unresized
/// img2img `graph` redraws: that of the picture it loads, among the `inputs`.
fn stitched(graph: &Value, inputs: &HashMap<String, Vec<u8>>) -> Option<(u32, u32)> {
    let keeps_source = graph.get("stitch").is_some()
        || (graph.get("encode").is_some() && graph.get("resize").is_none());
    if !keeps_source {
        return None;
    }
    let name = graph["picture-1"]["inputs"]["image"].as_str()?;
    let png = inputs.get(name)?;
    let side = |at: usize| Some(u32::from_be_bytes(png.get(at..at + 4)?.try_into().ok()?));
    Some((side(16)?, side(20)?))
}

/// A PNG of `width` by `height` in a colour of `seed`; of RGBA, its right half transparent, when
/// `cut`.
fn png(width: u32, height: u32, seed: u64, cut: bool) -> Vec<u8> {
    let bytes = seed.to_le_bytes();
    let colour = [
        bytes[0],
        bytes[1].wrapping_add(80),
        bytes[2].wrapping_add(160),
    ];
    let data: Vec<u8> = if cut {
        (0..width * height)
            .flat_map(|at| {
                let alpha = if at % width < width / 2 { 255 } else { 0 };
                [colour[0], colour[1], colour[2], alpha]
            })
            .collect()
    } else {
        (0..width * height).flat_map(|_| colour).collect()
    };
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(if cut {
        png::ColorType::Rgba
    } else {
        png::ColorType::Rgb
    });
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
            let ((width, height), cut) = tooled(&graph, &world.inputs).unwrap_or_else(|| {
                (
                    stitched(&graph, &world.inputs).unwrap_or_else(|| size(&graph)),
                    false,
                )
            });
            let name = format!("ComfyUI_temp_{}_.png", world.pictures.len() + 1);
            world
                .pictures
                .insert(name.clone(), png(width, height, seed, cut));
            world.made.insert(id.clone(), name.clone());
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

/// `POST /history`: takes the prompts of `delete` out of the history.
async fn forget(State(world): State<Arc<Mutex<World>>>, Json(body): Json<Value>) -> Response {
    let mut world = world.lock().expect("the world of the stand-in");
    if world.down {
        return unavailable();
    }
    for id in body["delete"].as_array().into_iter().flatten() {
        let id = id.as_str().expect("a prompt id").to_owned();
        world.history.remove(&id);
        world.forgotten.push(id);
    }
    Json(json!({})).into_response()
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
    let found = match query.get("type").map(String::as_str) {
        Some("temp") => world.pictures.get(&name),
        Some("input") => {
            let folder = query.get("subfolder").cloned().unwrap_or_default();
            world.inputs.get(&format!("{folder}/{name}"))
        }
        _ => None,
    };
    match found {
        Some(bytes) => ([(header::CONTENT_TYPE, "image/png")], bytes.clone()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// `POST /upload/image`: keeps the file of the form in the folder its `subfolder` names.
async fn upload(
    State(world): State<Arc<Mutex<World>>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let boundary = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split_once("boundary="))
        .map(|(_, boundary)| format!("--{boundary}"))
        .expect("a form with its boundary");
    let mut folder = String::new();
    let mut file = None;
    let text = body.to_vec();
    let mut rest = &text[..];
    while let Some(at) = find(rest, boundary.as_bytes()) {
        rest = &rest[at + boundary.len()..];
        let Some(end) = find(rest, boundary.as_bytes()) else {
            break;
        };
        let part = &rest[..end];
        let Some(split) = find(part, b"\r\n\r\n") else {
            continue;
        };
        let head = String::from_utf8_lossy(&part[..split]).into_owned();
        // the content, without the line break before the next boundary
        let content = &part[split + 4..part.len() - 2];
        let quoted = |key: &str| {
            let from = head.find(&format!("{key}=\""))? + key.len() + 2;
            Some(head[from..from + head[from..].find('"')?].to_owned())
        };
        match (quoted("name").as_deref(), quoted("filename")) {
            (Some("subfolder"), _) => folder = String::from_utf8_lossy(content).into_owned(),
            (Some("image"), Some(name)) => file = Some((name, content.to_vec())),
            _ => {}
        }
    }
    let (name, bytes) = file.expect("a form with an image");
    let mut world = world.lock().expect("the world of the stand-in");
    world
        .uploads
        .push((format!("{folder}/{name}"), bytes.len()));
    world.inputs.insert(format!("{folder}/{name}"), bytes);
    Json(json!({"name": name, "subfolder": folder, "type": "input"})).into_response()
}

/// Where `needle` first is in `haystack`.
fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}
