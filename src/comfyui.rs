//! What the desk asks of `ComfyUI`, through its standard API, which plain `ComfyUI` and a
//! router in front of it both answer: which model files it has (its loader nodes list the
//! files of their folders, `GET /object_info/{node}`), and the pictures it draws. A graph is
//! queued (`POST /prompt`), its end is waited for in the history (`GET /history/{id}`), and
//! the picture it showed is fetched (`GET /view`).
use serde_json::{Value, json};
use std::fmt::Write as _;
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

/// Where `ComfyUI` lists the files of a folder of `models/`: a loader node and its input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Lister {
    pub node: &'static str,
    pub input: &'static str,
}

/// The lister of the folder the file at `path` (inside `models/`) lies in, and the name the
/// file goes by in its list. `None` for a folder no loader lists.
#[must_use]
pub fn lister(path: &str) -> Option<(Lister, String)> {
    let (folder, inside) = path.split_once('/')?;
    // ComfyUI matches extensions in any case
    let gguf = std::path::Path::new(inside)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("gguf"));
    let lister = |node, input| Lister { node, input };
    let by = match folder {
        "checkpoints" => lister("CheckpointLoaderSimple", "ckpt_name"),
        "diffusion_models" | "unet" if gguf => lister("UnetLoaderGGUF", "unet_name"),
        "diffusion_models" | "unet" => lister("UNETLoader", "unet_name"),
        "text_encoders" | "clip" if gguf => lister("CLIPLoaderGGUF", "clip_name"),
        "text_encoders" | "clip" => lister("CLIPLoader", "clip_name"),
        "clip_vision" => lister("CLIPVisionLoader", "clip_name"),
        "vae" => lister("VAELoader", "vae_name"),
        "vae_approx" => return Some((lister("VAELoader", "vae_name"), tiny(inside))),
        "loras" => lister("LoraLoaderModelOnly", "lora_name"),
        "ben3" => lister("BEN3RemoveBackground", "model_name"),
        "detection" => lister("SAM3DBody_Loader", "model_file"),
        "controlnet" => lister("ControlNetLoader", "control_net_name"),
        _ => return None,
    };
    Some((by, inside.to_owned()))
}

/// The name `VAELoader` lists a tiny autoencoder of `vae_approx/` by: the one its encoder and
/// decoder share (`taesdxl` of `taesdxl_decoder.safetensors`), or else its file name.
fn tiny(file: &str) -> String {
    match file.rsplit_once('_') {
        Some((pair, part)) if part.starts_with("encoder.") || part.starts_with("decoder.") => {
            pair.to_owned()
        }
        _ => file.to_owned(),
    }
}

/// The names `object_info`, the answer to `GET /object_info/{node}`, lists for `lister`, as
/// it lists them: none when the node is not there.
#[must_use]
pub fn names(object_info: &Value, lister: Lister) -> Vec<String> {
    let inputs = &object_info[lister.node]["input"];
    let input = ["required", "optional"]
        .iter()
        .map(|kind| &inputs[kind][lister.input])
        .find(|input| !input.is_null())
        .unwrap_or(&Value::Null);
    // older ComfyUI: [[names...], {...}]; newer: ["COMBO", {"options": [names...]}]
    let list = match &input[0] {
        Value::Array(list) => list,
        Value::String(kind) if kind == "COMBO" => match &input[1]["options"] {
            Value::Array(list) => list,
            _ => return Vec::new(),
        },
        _ => return Vec::new(),
    };
    list.iter()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

/// Whether `object_info`, the answer to `GET /object_info/{node}`, lists `input` under
/// `required` or `optional` of `node`.
#[must_use]
pub fn has_input(object_info: &Value, node: &str, input: &str) -> bool {
    let inputs = &object_info[node]["input"];
    ["required", "optional"]
        .iter()
        .any(|kind| !inputs[kind][input].is_null())
}

/// ComfyUI node capabilities required by `Family::Ideogram46` (ComfyUI v0.48+).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Ideogram46Support {
    /// `Ideogram4Scheduler` with its `alpha` input (introduced in ComfyUI v0.48).
    pub scheduler_alpha: bool,
    /// `Ideogram46Snapback` post-processing node.
    pub snapback: bool,
    /// `Ideogram46MagicPrompt` prompt-expansion node (required when a model uses a magic-prompt LoRA).
    pub magic_prompt: bool,
}

impl Ideogram46Support {
    /// Full support with all Ideogram 4.6 nodes present.
    pub const ALL: Self = Self {
        scheduler_alpha: true,
        snapback: true,
        magic_prompt: true,
    };

    /// Descriptions of required nodes (or inputs) missing for a model that `needs_magic_prompt`.
    #[must_use]
    pub fn missing_reasons(self, needs_magic_prompt: bool) -> Vec<&'static str> {
        let mut reasons = Vec::new();
        if !self.scheduler_alpha {
            reasons.push("Ideogram4Scheduler (alpha)");
        }
        if !self.snapback {
            reasons.push("Ideogram46Snapback");
        }
        if needs_magic_prompt && !self.magic_prompt {
            reasons.push("Ideogram46MagicPrompt");
        }
        reasons
    }

    /// Whether ComfyUI satisfies all node requirements for a model that `needs_magic_prompt`.
    #[must_use]
    pub const fn ready(self, needs_magic_prompt: bool) -> bool {
        self.scheduler_alpha && self.snapback && (!needs_magic_prompt || self.magic_prompt)
    }
}
/// A picture `ComfyUI` made, as `GET /view` fetches it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    pub filename: String,
    pub subfolder: String,
    /// Where it lies: `temp` for one only shown, `output` for one saved.
    pub kind: String,
}

/// Where a queued prompt stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Progress {
    /// Queued, or being made.
    Working,
    /// Made: the pictures it showed or saved.
    Done(Vec<Picture>),
    Failed(String),
    /// Neither made nor known to be queued.
    Unknown,
}

/// Why a graph is not known to be queued.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unsent {
    /// `ComfyUI` answered, and did not queue it: why, from its answer.
    Refused(String),
    /// No answer came, or one that does not tell: it may have queued it or not.
    Unanswered(String),
}

/// A prompt id made of `bits`, which the caller makes its own: a UUID of version 8 (the one
/// made in a way of one's own) in the canonical form, lowercase with hyphens, which is the
/// only one `ComfyUI` takes from the one who queues.
#[must_use]
pub fn prompt_id(bits: u128) -> String {
    let mut bytes = bits.to_be_bytes();
    bytes[6] = (bytes[6] & 0x0f) | 0x80;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex = bytes.iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    });
    format!(
        "{}-{}-{}-{}-{}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// Reads the answer to `POST /prompt` for a graph sent under `id`: the id it was queued
/// under, or why it is not known to be. `ComfyUI` answers 400 for a graph it does not queue;
/// an error of the server, or of a router in front of it, may come after it was queued.
///
/// # Errors
///
/// [`Unsent`]: whether the graph was refused, or may have been queued.
pub fn queued_as(status: u16, body: &str, id: &str) -> Result<String, Unsent> {
    match status {
        200..300 => {
            let answer = serde_json::from_str::<Value>(body).ok();
            let told = answer.and_then(|answer| answer["prompt_id"].as_str().map(str::to_owned));
            Ok(told.unwrap_or_else(|| id.to_owned()))
        }
        400..500 => Err(Unsent::Refused(rejection(body))),
        _ => Err(Unsent::Unanswered(format!(
            "ComfyUI answered HTTP {status}: {}",
            body.chars().take(300).collect::<String>()
        ))),
    }
}

/// Why `POST /prompt` refused a graph, from its answer: what it said, and what it said of
/// each node it found wrong.
fn rejection(body: &str) -> String {
    let Ok(answer) = serde_json::from_str::<Value>(body) else {
        return body.chars().take(300).collect();
    };
    let mut parts = Vec::new();
    if let Some(message) = answer["error"]["message"].as_str() {
        parts.push(message.to_owned());
    }
    for node in answer["node_errors"]
        .as_object()
        .into_iter()
        .flat_map(|nodes| nodes.values())
    {
        for error in node["errors"].as_array().into_iter().flatten() {
            parts.push(format!(
                "{}: {} ({})",
                node["class_type"].as_str().unwrap_or("a node"),
                error["message"].as_str().unwrap_or("invalid"),
                error["details"].as_str().unwrap_or("")
            ));
        }
    }
    if parts.is_empty() {
        return body.chars().take(300).collect();
    }
    parts.join("; ")
}

/// Where prompt `id` stands, by `history`, the answer to `GET /history/{id}`.
#[must_use]
pub fn progress(history: &Value, id: &str) -> Progress {
    let Some(entry) = history.get(id) else {
        return Progress::Unknown;
    };
    let status = &entry["status"];
    if status["completed"] == true {
        return Progress::Done(pictures(&entry["outputs"]));
    }
    if status["status_str"] == "error" {
        return Progress::Failed(failure(&status["messages"]));
    }
    Progress::Working
}

/// Whether `filename` is a saved video artifact (e.g. from `SaveVideo`, which ComfyUI emits
/// under `"images"` alongside `"animated": [true]`) rather than a still picture.
fn is_video_filename(filename: &str) -> bool {
    std::path::Path::new(filename)
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|ext| {
            ext.eq_ignore_ascii_case("mp4")
                || ext.eq_ignore_ascii_case("webm")
                || ext.eq_ignore_ascii_case("mov")
                || ext.eq_ignore_ascii_case("mkv")
        })
}

/// The pictures the output nodes of a prompt showed or saved (excluding video files).
fn pictures(outputs: &Value) -> Vec<Picture> {
    let images = outputs
        .as_object()
        .into_iter()
        .flat_map(|outputs| outputs.values())
        .flat_map(|output| output["images"].as_array().into_iter().flatten());
    images
        .filter_map(|image| {
            let filename = image["filename"].as_str()?;
            if is_video_filename(filename) {
                return None;
            }
            Some(Picture {
                filename: filename.to_owned(),
                subfolder: image["subfolder"].as_str().unwrap_or_default().to_owned(),
                kind: image["type"].as_str().unwrap_or("output").to_owned(),
            })
        })
        .collect()
}

/// Extracts saved artifact descriptors from a ComfyUI `/history/{id}` `outputs` object whose
/// filenames end with `ext` (case-insensitive, e.g. `".glb"`, `".mp4"`, `".fbx"`, `".json"`).
///
/// Inspects ComfyUI `v0.47.1` `"3d"` (`SaveGLB` / `UI.Saved3DModels`), `"images"` (`SaveVideo`),
/// and custom-node artifact keys (`"files"`, `"pointcloud"`, `"cameras"`, `"skeleton"`, `"json"`,
/// `"text"`).
#[must_use]
pub fn artifact_entries(outputs: &Value, ext: &str) -> Vec<Picture> {
    let wanted = ext.to_ascii_lowercase();
    let mut found = Vec::new();
    let Some(nodes) = outputs.as_object() else {
        return found;
    };
    for node_out in nodes.values() {
        for key in [
            "3d",
            "images",
            "files",
            "pointcloud",
            "cameras",
            "skeleton",
            "json",
            "text",
        ] {
            if let Some(arr) = node_out.get(key).and_then(Value::as_array) {
                for item in arr {
                    if let Some(filename) = item.get("filename").and_then(Value::as_str)
                        && filename.to_ascii_lowercase().ends_with(&wanted)
                    {
                        found.push(Picture {
                            filename: filename.to_owned(),
                            subfolder: item
                                .get("subfolder")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_owned(),
                            kind: item
                                .get("type")
                                .and_then(Value::as_str)
                                .unwrap_or("output")
                                .to_owned(),
                        });
                    }
                }
            }
        }
    }
    found
}

/// Why a prompt failed, from the messages of its status.
fn failure(messages: &Value) -> String {
    for message in messages.as_array().into_iter().flatten() {
        match message[0].as_str() {
            Some("execution_error") => {
                let detail = &message[1];
                return format!(
                    "{}: {}",
                    detail["node_type"].as_str().unwrap_or("a node"),
                    detail["exception_message"]
                        .as_str()
                        .unwrap_or("failed")
                        .trim()
                );
            }
            Some("execution_interrupted") => return "interrupted in ComfyUI".into(),
            _ => {}
        }
    }
    "ComfyUI reported an error without a message".into()
}

/// The query of `GET /view` that fetches `picture`.
#[must_use]
pub fn view_query(picture: &Picture) -> String {
    format!(
        "filename={}&subfolder={}&type={}",
        encoded(&picture.filename),
        encoded(&picture.subfolder),
        encoded(&picture.kind)
    )
}

/// `text` as a component of a query: the bytes RFC 3986 does not leave unreserved as `%XX`.
fn encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

/// Whether `queue`, the answer to `GET /queue`, shows prompt `id` as the one running.
#[must_use]
pub fn running(queue: &Value, id: &str) -> bool {
    queue["queue_running"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|entry| entry[1] == id)
}

/// Whether `queue`, the answer to `GET /queue`, shows prompt `id`, running or waiting.
#[must_use]
pub fn queued(queue: &Value, id: &str) -> bool {
    ["queue_running", "queue_pending"]
        .into_iter()
        .flat_map(|key| queue[key].as_array().into_iter().flatten())
        .any(|entry| entry[1] == id)
}

/// How much memory `ComfyUI` has free, in bytes, from `stats`, the answer to
/// `GET /system_stats`: that of its graphics cards and that of the machine, where a model that
/// does not fit on the card lies for the most part. `None` when the answer does not tell.
#[must_use]
pub fn free_memory(stats: &Value) -> Option<u64> {
    let cards: Option<u64> = stats["devices"]
        .as_array()?
        .iter()
        .map(|card| card["vram_free"].as_u64())
        .sum();
    Some(cards? + stats["system"]["ram_free"].as_u64()?)
}

/// What a look at the memory `ComfyUI` has free tells, while it lets go of its models.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// Memory is coming back, or has only just stopped to.
    Wait,
    /// Nothing has come back yet: `ComfyUI` is to be asked again, in case it did not hear.
    Ask,
    /// It has let go.
    Done,
}

/// How many looks in a row without growth of the free memory tell that `ComfyUI` has let go.
const CALM: u32 = 2;
/// How many looks the models it holds are given to begin to leave.
const PATIENCE: u32 = 10;
/// How much the free memory may grow between two looks without a model leaving: what other
/// programs give back. A model that leaves frees several times as much in that time.
const RIPPLE: u64 = 512 << 20;

/// Watches the memory `ComfyUI` has free while it lets go of the models it holds: it has let
/// go once that has grown and no longer does. `ComfyUI` answers a request to let go before it
/// does, and its worker may sleep through one that comes between two prompts, so while no
/// memory has come back it is asked again, which wakes it.
#[derive(Debug)]
pub struct LettingGo {
    /// What was free at the last look that told.
    last: Option<u64>,
    /// How many looks in a row found no growth.
    calm: u32,
    /// Memory has come back since `ComfyUI` was asked.
    grew: bool,
}

impl LettingGo {
    /// `before`: what was free before `ComfyUI` was asked to let go.
    #[must_use]
    pub const fn new(before: Option<u64>) -> Self {
        Self {
            last: before,
            calm: 0,
            grew: false,
        }
    }

    /// Takes the next look at the free memory.
    pub fn look(&mut self, free: Option<u64>) -> Look {
        let grew = matches!((self.last, free), (Some(last), Some(free)) if free > last + RIPPLE);
        self.last = free.or(self.last);
        if grew {
            self.grew = true;
            self.calm = 0;
            return Look::Wait;
        }
        self.calm += 1;
        // nothing came back yet: the models are given longer to begin to leave
        let enough = if self.grew { CALM } else { PATIENCE };
        if self.calm >= enough {
            Look::Done
        } else if self.grew {
            Look::Wait
        } else {
            Look::Ask
        }
    }
}

/// How long a question that is answered at once is given.
const QUICK: Duration = Duration::from_secs(30);
/// How long a picture is given to come.
const FETCH: Duration = Duration::from_mins(2);
/// How often the history is read while a prompt is made.
pub const LOOK: Duration = Duration::from_millis(100);
/// How often the free memory is read while `ComfyUI` lets go of its models.
const WATCH: Duration = Duration::from_millis(500);
/// How long `ComfyUI` is given to let go of its models.
const LETTING_GO: Duration = Duration::from_secs(30);

/// A ComfyUI the desk asks, at its base address.
#[derive(Debug, Clone)]
pub struct ComfyUi {
    base: String,
    http: reqwest::Client,
}

impl ComfyUi {
    #[must_use]
    pub fn new(base: &str, http: reqwest::Client) -> Self {
        Self {
            base: base.trim_end_matches('/').to_owned(),
            http,
        }
    }

    /// Which of the model files at `paths` (inside `models/`) it has: each loader that lists
    /// any of them is asked once.
    ///
    /// # Errors
    ///
    /// Tells which question it did not answer, or answered with other than JSON.
    pub async fn installed<'a>(
        &self,
        paths: impl IntoIterator<Item = &'a str>,
    ) -> Result<Installed, String> {
        let listers: HashSet<Lister> = paths
            .into_iter()
            .filter_map(lister)
            .map(|(by, _)| by)
            .collect();
        let mut installed = Installed::default();
        for by in listers {
            let url = format!("{}/object_info/{}", self.base, by.node);
            let answer = self
                .http
                .get(&url)
                .send()
                .await
                .map_err(|error| crate::whole(&error))?;
            let status = answer.status();
            if !status.is_success() {
                return Err(format!("{url}: HTTP {status}"));
            }
            let object_info: Value = answer
                .json()
                .await
                .map_err(|error| format!("{url}: {}", crate::whole(&error)))?;
            installed.insert(by, names(&object_info, by));
        }
        Ok(installed)
    }

    /// Queues `graph` under prompt `id`, which the caller chose: one whose request was broken
    /// off is found by it. Answers with the id it was queued under, which is `id` unless
    /// `ComfyUI` does not take one from the caller.
    ///
    /// # Errors
    ///
    /// [`Unsent`]: whether the graph was refused, or may have been queued.
    pub async fn submit(&self, graph: &Value, id: &str) -> Result<String, Unsent> {
        let answer = self
            .http
            .post(format!("{}/prompt", self.base))
            .json(&json!({"prompt": graph, "client_id": "image-desk", "prompt_id": id}))
            .timeout(QUICK)
            .send()
            .await
            .map_err(|error| Unsent::Unanswered(crate::whole(&error)))?;
        let status = answer.status();
        let body = answer.text().await.unwrap_or_default();
        queued_as(status.as_u16(), &body, id)
    }

    /// Where prompt `id` stands: what the history says, and while it holds nothing of the
    /// prompt, whether the queue does.
    ///
    /// # Errors
    ///
    /// Tells which question `ComfyUI` did not answer.
    pub async fn look(&self, id: &str) -> Result<Progress, String> {
        let history = format!("/history/{id}");
        let told = progress(&self.json(&history).await?, id);
        if told != Progress::Unknown {
            return Ok(told);
        }
        if queued(&self.json("/queue").await?, id) {
            return Ok(Progress::Working);
        }
        // a prompt leaves the queue for the history: one that ended between the two
        // questions is in the history now
        Ok(progress(&self.json(&history).await?, id))
    }

    /// Waits until prompt `id` is made, and answers with the pictures it showed.
    ///
    /// # Errors
    ///
    /// Tells why it failed, that `ComfyUI` neither made it nor has it queued, or which
    /// question it did not answer.
    pub async fn made(&self, id: &str) -> Result<Vec<Picture>, String> {
        loop {
            match self.look(id).await? {
                Progress::Working => tokio::time::sleep(LOOK).await,
                Progress::Done(pictures) => return Ok(pictures),
                Progress::Failed(why) => return Err(why),
                Progress::Unknown => {
                    return Err(format!("ComfyUI neither made nor queues prompt {id}"));
                }
            }
        }
    }

    /// The bytes of `picture`, or `None` when `ComfyUI` does not have it (any more).
    ///
    /// # Errors
    ///
    /// Tells that `ComfyUI` did not serve it, and why.
    pub async fn picture(&self, picture: &Picture) -> Result<Option<Vec<u8>>, String> {
        let url = format!("{}/view?{}", self.base, view_query(picture));
        let answer = self
            .http
            .get(&url)
            .timeout(FETCH)
            .send()
            .await
            .map_err(|error| format!("{url}: {}", crate::whole(&error)))?;
        if answer.status() == reqwest::StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let bytes = answer
            .error_for_status()
            .map_err(|error| format!("{url}: {}", crate::whole(&error)))?
            .bytes()
            .await
            .map_err(|error| format!("{url}: {}", crate::whole(&error)))?;
        Ok(Some(bytes.to_vec()))
    }

    /// Takes prompt `id` out of the queue, and interrupts it when it is the one running.
    ///
    /// # Errors
    ///
    /// Tells which question `ComfyUI` did not answer.
    pub async fn stop(&self, id: &str) -> Result<(), String> {
        self.post("/queue", &json!({"delete": [id]})).await?;
        if running(&self.json("/queue").await?, id) {
            self.post("/interrupt", &json!({"prompt_id": id})).await?;
        }
        Ok(())
    }

    /// Asks `ComfyUI` to let go of the models it holds, which it does once it has made the
    /// prompt it is making, if any, and answers before it does.
    ///
    /// # Errors
    ///
    /// Tells that `ComfyUI` did not take the request, and why.
    pub async fn free(&self) -> Result<(), String> {
        self.post(
            "/free",
            &json!({"unload_models": true, "free_memory": true}),
        )
        .await
    }

    /// Has `ComfyUI` let go of the models it holds, and waits until it has: a prompt given to
    /// it before then would be made first, with its model beside those that were to go. So
    /// the memory it has free is watched until it has come back ([`LettingGo`]), and it is
    /// asked again while none has. The wait ends after a while whatever the memory does.
    ///
    /// # Errors
    ///
    /// Tells that `ComfyUI` did not take the request, and why.
    pub async fn let_go(&self) -> Result<(), String> {
        let mut watch = LettingGo::new(self.free_memory().await);
        self.free().await?;
        let deadline = tokio::time::Instant::now() + LETTING_GO;
        loop {
            tokio::time::sleep(WATCH).await;
            match watch.look(self.free_memory().await) {
                Look::Done => return Ok(()),
                Look::Ask => self.free().await?,
                Look::Wait => {}
            }
            if tokio::time::Instant::now() >= deadline {
                return Ok(());
            }
        }
    }

    /// What `ComfyUI` has free, or `None` when it does not tell.
    async fn free_memory(&self) -> Option<u64> {
        free_memory(&self.json("/system_stats").await.ok()?)
    }

    /// The JSON `ComfyUI` answers to `GET {path}`.
    async fn json(&self, path: &str) -> Result<Value, String> {
        let url = format!("{}{path}", self.base);
        let answer = self
            .http
            .get(&url)
            .timeout(QUICK)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| format!("{url}: {}", crate::whole(&error)))?;
        answer
            .json()
            .await
            .map_err(|error| format!("{url}: {}", crate::whole(&error)))
    }

    /// Uploads `png` into the folder `folder` of the input of `ComfyUI`, named `name`, in place
    /// of a file of that name, and answers with the name `LoadImage` loads it by.
    ///
    /// # Errors
    ///
    /// Tells why `ComfyUI` did not take it.
    pub async fn upload(&self, folder: &str, name: &str, png: &[u8]) -> Result<String, String> {
        self.upload_file(folder, name, "image/png", png).await
    }

    /// Uploads arbitrary file bytes (e.g. PNG image or `.glb` 3D mesh) into `input/{folder}/{name}`
    /// via `POST /upload/image` and returns the relative path inside ComfyUI's `input/` directory.
    ///
    /// # Errors
    ///
    /// Tells why `ComfyUI` did not take it.
    pub async fn upload_file(
        &self,
        folder: &str,
        name: &str,
        content_type: &str,
        bytes: &[u8],
    ) -> Result<String, String> {
        let url = format!("{}/upload/image", self.base);
        let boundary = format!("image-desk-{}", crate::jobs::now());
        let fields = [
            ("type", "input"),
            ("subfolder", folder),
            ("overwrite", "true"),
        ];
        let body = crate::multipart::form(&boundary, &fields, ("image", name, content_type, bytes));
        let answer: Value = self
            .http
            .post(&url)
            .header(
                reqwest::header::CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(body)
            .timeout(FETCH)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| format!("{url}: {}", crate::whole(&error)))?
            .json()
            .await
            .map_err(|error| format!("{url}: {}", crate::whole(&error)))?;
        uploaded_name(&answer).map_err(|error| format!("{url}: {error}"))
    }

    /// Raw history entry for prompt `id` (`GET /history/{id}`), or `None` when not present.
    ///
    /// # Errors
    ///
    /// Tells why `ComfyUI` did not answer.
    pub async fn history_entry(&self, id: &str) -> Result<Option<Value>, String> {
        let history = self.json(&format!("/history/{id}")).await?;
        Ok(history.get(id).cloned())
    }

    /// Takes prompt `id`, with the graph and the prompts it held, out of the history of
    /// `ComfyUI`.
    ///
    /// # Errors
    ///
    /// Tells why `ComfyUI` did not take it out.
    pub async fn forget(&self, id: &str) -> Result<(), String> {
        self.post("/history", &json!({"delete": [id]})).await
    }

    /// Fetches `GET /object_info/{node}` as JSON.
    async fn object_info(&self, node: &str) -> Result<Value, String> {
        let url = format!("{}/object_info/{node}", self.base);
        self.http
            .get(&url)
            .timeout(QUICK)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| format!("{url}: {}", crate::whole(&error)))?
            .json()
            .await
            .map_err(|error| format!("{url}: {}", crate::whole(&error)))
    }

    /// Whether `ComfyUI` has every node of `nodes`.
    ///
    /// # Errors
    ///
    /// Tells why `ComfyUI` could not be asked.
    pub async fn has_nodes(&self, nodes: &[&str]) -> Result<bool, String> {
        for node in nodes {
            let answer = self.object_info(node).await?;
            if answer.get(node).is_none() {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Probes the ComfyUI v0.48+ nodes required by `Family::Ideogram46`:
    /// `Ideogram4Scheduler` (specifically its `alpha` input), `Ideogram46Snapback`, and
    /// `Ideogram46MagicPrompt`.
    ///
    /// # Errors
    ///
    /// Tells why `ComfyUI` could not be asked.
    pub async fn ideogram46_support(&self) -> Result<Ideogram46Support, String> {
        let scheduler = self.object_info("Ideogram4Scheduler").await?;
        let snapback = self.object_info("Ideogram46Snapback").await?;
        let magic_prompt = self.object_info("Ideogram46MagicPrompt").await?;
        Ok(Ideogram46Support {
            scheduler_alpha: has_input(&scheduler, "Ideogram4Scheduler", "alpha"),
            snapback: snapback.get("Ideogram46Snapback").is_some(),
            magic_prompt: magic_prompt.get("Ideogram46MagicPrompt").is_some(),
        })
    }

    async fn post(&self, path: &str, body: &Value) -> Result<(), String> {
        let url = format!("{}{path}", self.base);
        self.http
            .post(&url)
            .json(body)
            .timeout(QUICK)
            .send()
            .await
            .and_then(reqwest::Response::error_for_status)
            .map_err(|error| format!("{url}: {}", crate::whole(&error)))?;
        Ok(())
    }
}

/// The nodes an inpaint is drawn with that ComfyUI does not bring: those of
/// [`INPAINT_PACKAGE`].
pub const INPAINT_NODES: [&str; 2] = ["InpaintCropImproved", "InpaintStitchImproved"];

/// The custom nodes an inpaint needs, at the commit the desk is drawn with.
pub const INPAINT_PACKAGE: &str =
    "lquesada/ComfyUI-Inpaint-CropAndStitch at 6005efc02f7745649118edd89cdd084c2b9bd3ae";

/// The nodes a tool of `kind` is run by, checked via `GET /object_info/{node}`.
#[must_use]
pub const fn tool_nodes(kind: image_desk_catalog::ToolKind) -> &'static [&'static str] {
    match kind {
        image_desk_catalog::ToolKind::KandinskyImageSr => {
            &["KandinskySRModelLoader", "KandinskySRUpscale"]
        }
        image_desk_catalog::ToolKind::Ben3 => &["BEN3RemoveBackground"],
        image_desk_catalog::ToolKind::Sam3dBody => &[
            "SAM3DBody_Loader",
            "SAM3DBody_Predict",
            "SAM3DBody_Render",
            "BuildPoseFile",
            "SaveGLB",
        ],
        image_desk_catalog::ToolKind::MiniminiH3Turnaround => &[
            "OrbitX2VLoadH3UNET",
            "LoraLoaderModelOnly",
            "MiniMaxH3ImageToVideo",
            "CreateVideo",
            "SaveVideo",
        ],
        image_desk_catalog::ToolKind::VggtGeometry => &["VideoPoseEstimator"],
        image_desk_catalog::ToolKind::Trellis2 => &[
            "CLIPVisionLoader",
            "Trellis2Conditioning",
            "EmptyTrellis2LatentStructure",
            "VaeDecodeStructureTrellis2",
            "Trellis2ShapeStage",
            "VaeDecodeShapeTrellis",
            "Trellis2TextureStage",
            "VaeDecodeTextureTrellis",
            "MeshSmoothNormals",
            "PaintMesh",
            "SaveGLB",
        ],
        image_desk_catalog::ToolKind::Hunyuan3d => &[
            "ImageOnlyCheckpointLoader",
            "CLIPVisionEncode",
            "Hunyuan3Dv2Conditioning",
            "Hunyuan3Dv2ConditioningMultiView",
            "EmptyLatentHunyuan3Dv2",
            "VAEDecodeHunyuan3D",
            "VoxelToMesh",
            "SaveGLB",
        ],
        image_desk_catalog::ToolKind::UniRig => {
            &["UniRigLoadMesh", "UniRigLoadModel", "UniRigAutoRig"]
        }
        image_desk_catalog::ToolKind::MakeItAnimatable => &["MakeItAnimatableRig"],
    }
}

/// The custom nodes (or built-in ComfyUI version) a tool of `kind` requires.
#[must_use]
pub const fn tool_package(kind: image_desk_catalog::ToolKind) -> &'static str {
    match kind {
        image_desk_catalog::ToolKind::KandinskyImageSr => {
            "the-aSak/ComfyUI-KSR-Unofficial at d4d6038c91edf41ce6785ab36b848fe557d4c55e"
        }
        image_desk_catalog::ToolKind::Ben3 => {
            "custom nodes that have BEN3RemoveBackground, as the README tells"
        }
        image_desk_catalog::ToolKind::Sam3dBody
        | image_desk_catalog::ToolKind::Trellis2
        | image_desk_catalog::ToolKind::Hunyuan3d => "ComfyUI v0.47.1 built-in",
        image_desk_catalog::ToolKind::MiniminiH3Turnaround => {
            "OrientLuna/ComfyUI-OrbitX2V at db90cf62ea7555850404285af5f97d8863bd66ad"
        }
        image_desk_catalog::ToolKind::VggtGeometry => {
            "Alexankharin/camera-comfyUI at a2f48da1a4a282eae08966c58ca243658a4f7e84"
        }
        image_desk_catalog::ToolKind::UniRig => {
            "PozzettiAndrea/ComfyUI-UniRig at 69ee59dc459d2da7cb0291930c1f944886c31d7c"
        }
        image_desk_catalog::ToolKind::MakeItAnimatable => {
            "speige/ComfyUI_Make-It-Animatable at 486409c0843b66bd548a787516f0f987effe9aa1"
        }
    }
}

/// Whether `ComfyUI` has the model file at `path` for a tool whose nodes are `nodes_present`.
///
/// Folders backed by a ComfyUI `/object_info` loader combo (`lister(path).is_some()`) are checked
/// strictly against `installed`. Custom-node folders whose upstream nodes manage their own weights
/// internally without exposing a file combo (`vggt/`, `unirig/`, `make_it_animatable/`) are
/// considered satisfied once `nodes_present` is true.
#[must_use]
pub fn tool_has_file(installed: &Installed, nodes_present: bool, path: &str) -> bool {
    if lister(path).is_some() {
        installed.has(path)
    } else {
        nodes_present
    }
}

/// The name `LoadImage` loads an upload by, as `ComfyUI` answered it: its folder and its
/// name.
fn uploaded_name(answer: &Value) -> Result<String, String> {
    let name = answer["name"]
        .as_str()
        .ok_or_else(|| format!("the upload was not taken: {answer}"))?;
    Ok(match answer["subfolder"].as_str() {
        Some(folder) if !folder.is_empty() => format!("{folder}/{name}"),
        _ => name.to_owned(),
    })
}

/// The model files `ComfyUI` has, by the lists of its loaders.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Installed {
    /// For each lister, the names it lists by their form with `/` between folders, and as it
    /// lists them: `ComfyUI` on Windows lists the files of a subfolder with backslashes.
    lists: HashMap<Lister, HashMap<String, String>>,
}

impl Installed {
    /// Notes the names a lister listed.
    pub fn insert(&mut self, lister: Lister, names: impl IntoIterator<Item = String>) {
        let list = self.lists.entry(lister).or_default();
        list.extend(
            names
                .into_iter()
                .map(|name| (name.replace('\\', "/"), name)),
        );
    }

    /// The name of the file at `path` inside `models/`, as `ComfyUI` lists it, when it has
    /// it: a loader of the file takes it by that name.
    #[must_use]
    pub fn name(&self, path: &str) -> Option<&str> {
        let (by, name) = lister(path)?;
        self.lists.get(&by)?.get(&name).map(String::as_str)
    }

    /// Whether `ComfyUI` has the file at `path` inside `models/`.
    #[must_use]
    pub fn has(&self, path: &str) -> bool {
        self.name(path).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CHECKPOINTS: Lister = Lister {
        node: "CheckpointLoaderSimple",
        input: "ckpt_name",
    };
    const UNET: Lister = Lister {
        node: "UNETLoader",
        input: "unet_name",
    };
    const UNET_GGUF: Lister = Lister {
        node: "UnetLoaderGGUF",
        input: "unet_name",
    };
    const CLIP: Lister = Lister {
        node: "CLIPLoader",
        input: "clip_name",
    };
    const CLIP_GGUF: Lister = Lister {
        node: "CLIPLoaderGGUF",
        input: "clip_name",
    };
    const VAE: Lister = Lister {
        node: "VAELoader",
        input: "vae_name",
    };
    const LORAS: Lister = Lister {
        node: "LoraLoaderModelOnly",
        input: "lora_name",
    };

    #[test]
    fn an_upload_is_loaded_by_its_folder_and_name_as_comfyui_answered_them() {
        let loaded = |answer: Value| uploaded_name(&answer);
        assert_eq!(
            loaded(json!({"name": "ab12.png", "subfolder": "image-desk", "type": "input"})),
            Ok("image-desk/ab12.png".to_owned())
        );
        assert_eq!(
            loaded(json!({"name": "ab12.png", "subfolder": ""})),
            Ok("ab12.png".to_owned())
        );
        assert!(loaded(json!({"error": "x"})).is_err());
    }

    #[test]
    fn each_folder_is_listed_by_its_loader_under_the_path_inside_it() {
        for (path, by, name) in [
            ("checkpoints/a.safetensors", CHECKPOINTS, "a.safetensors"),
            ("diffusion_models/a.safetensors", UNET, "a.safetensors"),
            ("unet/Sub/a.safetensors", UNET, "Sub/a.safetensors"),
            ("diffusion_models/a-Q8_0.gguf", UNET_GGUF, "a-Q8_0.gguf"),
            ("text_encoders/a.safetensors", CLIP, "a.safetensors"),
            ("clip/a.safetensors", CLIP, "a.safetensors"),
            ("text_encoders/a.gguf", CLIP_GGUF, "a.gguf"),
            ("vae/a.safetensors", VAE, "a.safetensors"),
            ("loras/Sub/a.safetensors", LORAS, "Sub/a.safetensors"),
            // the model of a tool, by the node that loads it
            (
                "ben3/ben3.pth",
                Lister {
                    node: "BEN3RemoveBackground",
                    input: "model_name",
                },
                "ben3.pth",
            ),
            (
                "controlnet/union-promax.safetensors",
                Lister {
                    node: "ControlNetLoader",
                    input: "control_net_name",
                },
                "union-promax.safetensors",
            ),
        ] {
            assert_eq!(lister(path), Some((by, name.to_owned())), "{path}");
        }
    }

    #[test]
    fn a_tiny_autoencoder_is_listed_with_the_vaes_by_the_name_of_its_pair() {
        // an image one is listed by the name its encoder and decoder share, once both are there
        assert_eq!(
            lister("vae_approx/taesdxl_decoder.safetensors"),
            Some((VAE, "taesdxl".to_owned()))
        );
        assert_eq!(
            lister("vae_approx/taef1_encoder.pth"),
            Some((VAE, "taef1".to_owned()))
        );
        // any other by its file name
        assert_eq!(
            lister("vae_approx/lighttaew2_1.safetensors"),
            Some((VAE, "lighttaew2_1.safetensors".to_owned()))
        );
    }

    #[test]
    fn a_folder_no_loader_lists_has_no_lister() {
        for path in ["upscale_models/a.pth", "a.safetensors", ""] {
            assert_eq!(lister(path), None, "{path}");
        }
    }

    #[test]
    fn names_are_read_from_either_form_of_a_list_input() {
        let old = json!({"VAELoader": {"input": {"required": {
            "vae_name": [["a.safetensors", "Sub\\b.safetensors", "pixel_space"]]
        }}}});
        assert_eq!(
            names(&old, VAE),
            ["a.safetensors", "Sub\\b.safetensors", "pixel_space"]
        );
        let combo = json!({"LoraLoaderModelOnly": {"input": {"required": {
            "model": ["MODEL"],
            "lora_name": ["COMBO", {"options": ["Sub/a.safetensors"]}],
            "strength_model": ["FLOAT", {"default": 1.0}]
        }}}});
        assert_eq!(names(&combo, LORAS), ["Sub/a.safetensors"]);
        let optional = json!({"UNETLoader": {"input": {"required": {}, "optional": {
            "unet_name": [["a.safetensors"]]
        }}}});
        assert_eq!(names(&optional, UNET), ["a.safetensors"]);
    }

    #[test]
    fn a_node_that_is_not_there_lists_nothing() {
        for answer in [
            json!({}),
            json!({"Other": {"input": {"required": {"unet_name": [["a"]]}}}}),
            json!({"UNETLoader": {"input": {"required": {"weight_dtype": [["default"]]}}}}),
            json!({"UNETLoader": {"input": {"required": {"unet_name": ["STRING"]}}}}),
            json!([]),
        ] {
            assert!(names(&answer, UNET).is_empty(), "{answer}");
        }
    }

    #[test]
    fn a_file_is_named_as_comfyui_lists_it() {
        // ComfyUI on Windows lists the files of a subfolder with backslashes
        let mut installed = Installed::default();
        installed.insert(
            LORAS,
            ["Sub\\a.safetensors".to_owned(), "b.safetensors".to_owned()],
        );
        installed.insert(VAE, ["taesdxl".to_owned()]);
        assert_eq!(
            installed.name("loras/Sub/a.safetensors"),
            Some("Sub\\a.safetensors")
        );
        assert!(installed.has("loras/Sub/a.safetensors"));
        assert_eq!(installed.name("loras/b.safetensors"), Some("b.safetensors"));
        assert_eq!(
            installed.name("vae_approx/taesdxl_decoder.pth"),
            Some("taesdxl")
        );
        assert_eq!(installed.name("loras/c.safetensors"), None);
    }

    #[test]
    fn a_prompt_id_is_a_uuid_in_the_one_form_comfyui_takes() {
        let id = prompt_id(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef);
        assert_eq!(id, "01234567-89ab-8def-8123-456789abcdef");
        assert_eq!(
            prompt_id(u128::MAX),
            "ffffffff-ffff-8fff-bfff-ffffffffffff",
            "version 8, variant of RFC 9562"
        );
        assert_eq!(prompt_id(0), "00000000-0000-8000-8000-000000000000");
        assert_ne!(prompt_id(1), prompt_id(2));
    }

    #[test]
    fn a_graph_is_queued_under_the_id_it_was_sent_with_or_the_one_comfyui_gave_it() {
        let id = "image-desk-1";
        let taken = format!(r#"{{"prompt_id": "{id}", "number": 3, "node_errors": {{}}}}"#);
        assert_eq!(queued_as(200, &taken, id), Ok(id.to_owned()));
        // a ComfyUI that does not take an id from the caller makes its own
        let own = r#"{"prompt_id": "0f0e0d0c-0b0a-4909-8807-060504030201", "number": 3}"#;
        assert_eq!(
            queued_as(200, own, id),
            Ok("0f0e0d0c-0b0a-4909-8807-060504030201".to_owned())
        );
        assert_eq!(queued_as(200, "{}", id), Ok(id.to_owned()), "no id told");
    }

    #[test]
    fn a_graph_comfyui_refused_says_which_node_was_wrong_and_an_error_of_the_server_may_have_been_queued()
     {
        let refused = r#"{"error": {"type": "prompt_outputs_failed_validation", "message": "Prompt outputs failed validation"},
            "node_errors": {"model": {"class_type": "UNETLoader", "errors": [{"message": "Value not in list", "details": "unet_name: 'x.safetensors' not in [...]"}]}}}"#;
        assert_eq!(
            queued_as(400, refused, "p"),
            Err(Unsent::Refused(
                "Prompt outputs failed validation; UNETLoader: Value not in list (unet_name: 'x.safetensors' not in [...])".into()
            ))
        );
        assert_eq!(
            queued_as(400, "not JSON", "p"),
            Err(Unsent::Refused("not JSON".into()))
        );
        for status in [500, 502, 503, 504] {
            assert!(
                matches!(
                    queued_as(status, "Bad Gateway", "p"),
                    Err(Unsent::Unanswered(_))
                ),
                "{status}"
            );
        }
    }

    #[test]
    fn a_prompt_the_history_does_not_hold_is_unknown_to_it() {
        // queued, running, or forgotten: the queue tells which
        assert_eq!(progress(&json!({}), "p1"), Progress::Unknown);
        let other =
            json!({"p2": {"status": {"status_str": "success", "completed": true}, "outputs": {}}});
        assert_eq!(progress(&other, "p1"), Progress::Unknown);
        let started =
            json!({"p1": {"status": {"status_str": "success", "completed": false}, "outputs": {}}});
        assert_eq!(progress(&started, "p1"), Progress::Working);
    }

    #[test]
    fn a_finished_prompt_names_the_pictures_it_showed() {
        let history = json!({"p1": {
            "status": {"status_str": "success", "completed": true, "messages": []},
            "outputs": {
                "picture": {"images": [
                    {"filename": "ComfyUI_temp_abcde_00001_.png", "subfolder": "", "type": "temp"},
                    {"filename": "b.png", "subfolder": "desk/a b", "type": "output"},
                ]},
            },
        }});
        assert_eq!(
            progress(&history, "p1"),
            Progress::Done(vec![
                Picture {
                    filename: "ComfyUI_temp_abcde_00001_.png".into(),
                    subfolder: String::new(),
                    kind: "temp".into(),
                },
                Picture {
                    filename: "b.png".into(),
                    subfolder: "desk/a b".into(),
                    kind: "output".into(),
                },
            ])
        );
    }

    #[test]
    fn a_failed_prompt_names_the_node_and_what_it_said() {
        let history = json!({"p1": {"status": {"status_str": "error", "completed": false, "messages": [
            ["execution_start", {}],
            ["execution_error", {"node_type": "SamplerCustomAdvanced", "exception_message": "CUDA out of memory\n"}],
        ]}}});
        assert_eq!(
            progress(&history, "p1"),
            Progress::Failed("SamplerCustomAdvanced: CUDA out of memory".into())
        );
        let stopped = json!({"p1": {"status": {"status_str": "error", "messages": [["execution_interrupted", {}]]}}});
        assert_eq!(
            progress(&stopped, "p1"),
            Progress::Failed("interrupted in ComfyUI".into())
        );
    }

    #[test]
    fn a_picture_is_fetched_by_its_name_folder_and_kind() {
        let picture = Picture {
            filename: "a b&c.png".into(),
            subfolder: "desk/x".into(),
            kind: "temp".into(),
        };
        assert_eq!(
            view_query(&picture),
            "filename=a%20b%26c.png&subfolder=desk%2Fx&type=temp"
        );
    }

    #[test]
    fn the_memory_comfyui_has_free_is_that_of_its_cards_and_of_the_machine() {
        let stats = json!({"system": {"ram_total": 64_000, "ram_free": 7_000}, "devices": [
            {"name": "cuda:0", "vram_total": 16_000, "vram_free": 1_000},
            {"name": "cuda:1", "vram_total": 12_000, "vram_free": 11_500},
        ]});
        assert_eq!(free_memory(&stats), Some(19_500));
        let no_card = json!({"system": {"ram_free": 7_000}, "devices": []});
        assert_eq!(free_memory(&no_card), Some(7_000));
        for untold in [
            json!({}),
            json!({"system": {"ram_free": 7_000}}),
            json!({"system": {"ram_free": 7_000}, "devices": [{"name": "cuda:0"}]}),
            json!({"system": {}, "devices": []}),
        ] {
            assert_eq!(free_memory(&untold), None, "{untold}");
        }
    }

    const GIB: u64 = 1 << 30;

    /// What the watch says to each of these readings of the free memory, in GiB.
    fn looks(watch: &mut LettingGo, free: &[u64]) -> Vec<Look> {
        free.iter()
            .map(|free| watch.look(Some(free * GIB)))
            .collect()
    }

    #[test]
    fn comfyui_has_let_go_once_its_free_memory_no_longer_grows() {
        use Look::{Done, Wait};
        // a model leaves the memory of the machine first, then that of the card
        let mut watch = LettingGo::new(Some(8 * GIB));
        assert_eq!(
            looks(&mut watch, &[16, 23, 30, 30, 30]),
            [Wait, Wait, Wait, Wait, Done],
            "no growth twice in a row"
        );
    }

    #[test]
    fn comfyui_is_asked_again_while_nothing_shows_that_it_heard() {
        use Look::{Ask, Done, Wait};
        let mut watch = LettingGo::new(Some(8 * GIB));
        assert_eq!(
            looks(&mut watch, &[8, 8, 20, 30, 30, 30]),
            [Ask, Ask, Wait, Wait, Wait, Done],
            "not asked again once memory came back"
        );
    }

    #[test]
    fn the_models_are_given_a_while_to_begin_to_leave_and_no_longer() {
        let mut watch = LettingGo::new(Some(8 * GIB));
        let said = looks(&mut watch, &[8; PATIENCE as usize]);
        let (last, before) = said.split_last().expect("looks");
        assert!(before.iter().all(|look| *look == Look::Ask), "{said:?}");
        assert_eq!(
            *last,
            Look::Done,
            "they are gone already, however that came about"
        );
    }

    #[test]
    fn what_others_give_back_is_not_taken_for_a_model_leaving() {
        let mut watch = LettingGo::new(Some(8 * GIB));
        assert_eq!(watch.look(Some(8 * GIB + 300 * (GIB >> 10))), Look::Ask);
        assert_eq!(watch.look(Some(7 * GIB)), Look::Ask);
    }

    #[test]
    fn a_look_that_does_not_tell_is_no_sign_of_memory_coming_back() {
        use Look::{Ask, Done, Wait};
        let mut watch = LettingGo::new(None);
        let said: Vec<Look> = (0..PATIENCE).map(|_| watch.look(None)).collect();
        assert_eq!(said.last(), Some(&Done), "{said:?}");
        // the next look that tells is compared with the last that did
        let mut watch = LettingGo::new(Some(8 * GIB));
        assert_eq!(watch.look(None), Ask);
        assert_eq!(watch.look(Some(30 * GIB)), Wait, "it grew in between");
        assert_eq!(looks(&mut watch, &[30, 30]), [Wait, Done]);
    }

    #[test]
    fn the_queue_tells_whether_a_prompt_runs_or_waits() {
        let queue = json!({"queue_running": [[3, "p1", {}, {}, []]], "queue_pending": [[4, "p2", {}, {}, []]]});
        assert!(running(&queue, "p1"), "p1 runs");
        assert!(!running(&queue, "p2"), "p2 only waits");
        assert!(queued(&queue, "p1") && queued(&queue, "p2"));
        assert!(!queued(&queue, "p3"), "p3 has ended");
        assert!(!queued(&json!({}), "p1"), "an empty answer");
    }

    #[test]
    fn a_file_is_there_when_the_lister_of_its_folder_lists_it() {
        let mut installed = Installed::default();
        installed.insert(
            UNET,
            ["a.safetensors".to_owned(), "Sub/b.safetensors".to_owned()],
        );
        installed.insert(VAE, ["v.safetensors".to_owned(), "taesdxl".to_owned()]);
        for (path, there) in [
            ("diffusion_models/a.safetensors", true),
            ("unet/a.safetensors", true),
            ("diffusion_models/Sub/b.safetensors", true),
            ("diffusion_models/b.safetensors", false),
            ("checkpoints/a.safetensors", false),
            ("diffusion_models/a.gguf", false),
            ("vae/v.safetensors", true),
            ("vae_approx/taesdxl_encoder.safetensors", true),
            ("vae_approx/taesd_encoder.safetensors", false),
            ("upscale_models/a.pth", false),
        ] {
            assert_eq!(installed.has(path), there, "{path}");
        }
    }

    #[test]
    fn detection_and_clip_vision_use_comfyui_core_listers_and_artifacts_read_3d_and_video() {
        assert_eq!(
            lister("detection/sam_3d_body_dinov3_bf16.safetensors"),
            Some((
                Lister {
                    node: "SAM3DBody_Loader",
                    input: "model_file",
                },
                "sam_3d_body_dinov3_bf16.safetensors".to_owned(),
            ))
        );
        assert_eq!(
            lister("clip_vision/dino_v3_L_naf_fp32.safetensors"),
            Some((
                Lister {
                    node: "CLIPVisionLoader",
                    input: "clip_name",
                },
                "dino_v3_L_naf_fp32.safetensors".to_owned(),
            ))
        );

        let outputs = json!({
            "mesh": {
                "3d": [{"filename": "image-desk-mesh_00001_.glb", "subfolder": "", "type": "output"}]
            },
            "video": {
                "images": [{"filename": "image-desk-turnaround_00001_.mp4", "subfolder": "video", "type": "output"}],
                "animated": [true]
            },
            "picture": {
                "images": [{"filename": "frame_00001_.png", "subfolder": "", "type": "temp"}]
            }
        });
        // `pictures` returns still PNG frames only, not SaveVideo `.mp4` outputs.
        let pics = pictures(&outputs);
        assert_eq!(pics.len(), 1);
        assert_eq!(pics[0].filename, "frame_00001_.png");

        let glbs = artifact_entries(&outputs, ".glb");
        assert_eq!(glbs.len(), 1);
        assert_eq!(glbs[0].filename, "image-desk-mesh_00001_.glb");
        assert_eq!(glbs[0].kind, "output");

        let mp4s = artifact_entries(&outputs, ".mp4");
        assert_eq!(mp4s.len(), 1);
        assert_eq!(mp4s[0].filename, "image-desk-turnaround_00001_.mp4");
        assert_eq!(mp4s[0].subfolder, "video");
    }

    #[test]
    fn ideogram_46_node_support_distinguishes_v047_from_v048() {
        let v047_scheduler = json!({
            "Ideogram4Scheduler": {
                "input": {
                    "required": {"steps": ["INT"], "width": ["INT"], "height": ["INT"], "mu": ["FLOAT"], "std": ["FLOAT"]},
                    "optional": {}
                }
            }
        });
        let v048_scheduler = json!({
            "Ideogram4Scheduler": {
                "input": {
                    "required": {"steps": ["INT"]},
                    "optional": {"alpha": ["FLOAT", {"default": 0.5}]}
                }
            }
        });
        assert!(!has_input(&v047_scheduler, "Ideogram4Scheduler", "alpha"));
        assert!(has_input(&v048_scheduler, "Ideogram4Scheduler", "alpha"));

        let v047 = Ideogram46Support {
            scheduler_alpha: false,
            snapback: false,
            magic_prompt: false,
        };
        assert!(!v047.ready(false));
        assert_eq!(
            v047.missing_reasons(true),
            [
                "Ideogram4Scheduler (alpha)",
                "Ideogram46Snapback",
                "Ideogram46MagicPrompt"
            ]
        );
        let no_magic = Ideogram46Support {
            scheduler_alpha: true,
            snapback: true,
            magic_prompt: false,
        };
        assert!(no_magic.ready(false));
        assert!(!no_magic.ready(true));
        assert_eq!(no_magic.missing_reasons(true), ["Ideogram46MagicPrompt"]);
        assert!(Ideogram46Support::ALL.ready(true));
        assert!(Ideogram46Support::ALL.missing_reasons(true).is_empty());
    }
}
