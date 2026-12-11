//! The model catalog of image-desk: the models it offers, the tools it does more with a picture
//! by (an upscaler, a background remover), the files each of them needs in the `models/`
//! folder of ComfyUI, and the settings they are drawn with. A catalog is YAML; this
//! crate reads one, checks it and joins catalogs, and does nothing else: it fetches and opens
//! nothing, so that the server and the launcher share its types, validation and how catalogs
//! are named.
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fmt,
    path::{Path, PathBuf},
};

/// Where a catalog is read from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    File(PathBuf),
    Web(String),
}

/// The browser's name the desk fetches what is published with (models, catalogs, the sources
/// of the tag dictionary): a CDN may refuse a name it does not know.
pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36";

/// Refuses `url` unless it is fetched over https, or over http from this machine alone
/// (`127.0.0.1`, `[::1]`, `localhost`), where nothing on the way can change what comes.
///
/// # Errors
///
/// Tells, with the address, that it is not.
pub fn web_checked(url: &str) -> Result<(), String> {
    let refused = || {
        Err(format!(
            "{url} is not https: what is fetched from the web comes over https, or over http \
             from this machine alone (127.0.0.1, localhost)"
        ))
    };
    if let Some(rest) = url.strip_prefix("https://") {
        return if rest.is_empty() { refused() } else { Ok(()) };
    }
    let Some(rest) = url.strip_prefix("http://") else {
        return refused();
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = if let Some(bracketed) = authority.strip_prefix('[') {
        bracketed.split_once(']').map_or("", |(host, _)| host)
    } else {
        authority.split(':').next().unwrap_or_default()
    };
    if !authority.contains('@') && matches!(host, "127.0.0.1" | "localhost" | "::1") {
        Ok(())
    } else {
        refused()
    }
}

/// Whether `text` is an http or https address: the desk's settings name a place on the web so
/// (a catalog, ComfyUI), and anything else a file.
#[must_use]
pub fn is_web(text: &str) -> bool {
    ["http://", "https://"]
        .iter()
        .any(|scheme| text.len() > scheme.len() && text.starts_with(scheme))
}

impl Source {
    /// The source an entry of a list of catalogs names: an http or https address, or else a
    /// file, a relative path being from `folder` (the folder of the settings that list it).
    #[must_use]
    pub fn of(entry: &str, folder: &Path) -> Self {
        if is_web(entry) {
            Self::Web(entry.to_owned())
        } else {
            Self::File(folder.join(entry))
        }
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(path) => write!(f, "{}", path.display()),
            Self::Web(url) => f.write_str(url),
        }
    }
}

/// The models of one or more catalogs, and the files they need.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    /// Each file by its path inside `models/`, such as `vae/flux2-vae.safetensors`. A file
    /// that several models need is told once.
    #[serde(default, deserialize_with = "each_once")]
    pub files: BTreeMap<String, File>,
    /// The models, in the order they are offered.
    #[serde(default)]
    pub models: Vec<Model>,
    /// The tools, in the order they are offered.
    #[serde(default)]
    pub tools: Vec<Tool>,
    /// The `ControlNet` models, in the order they are offered.
    #[serde(default)]
    pub controlnets: Vec<ControlNet>,
    /// Curated bundles of entries (and optional custom nodes), in the order they are offered.
    #[serde(default)]
    pub bundles: Vec<Bundle>,
}

/// A curated set of catalog entries (and optional custom nodes) installed together.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Bundle {
    /// Names the bundle for good; no other bundle has it.
    pub id: String,
    /// What the bundle is called on the page.
    pub name: String,
    /// Optional one-line description of what the bundle enables.
    #[serde(default)]
    pub summary: String,
    /// IDs of catalog entries (`models`, `controlnets`, `tools`) included in this bundle.
    pub entries: Vec<String>,
    /// Optional custom node IDs required by this bundle.
    #[serde(default)]
    pub nodes: Vec<String>,
}

/// A `ControlNet` model the desk offers for pose/composition guidance.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlNet {
    /// Names the `ControlNet` for good; no model, tool, or other `ControlNet` has it.
    pub id: String,
    pub family: Family,
    /// What the `ControlNet` is called on the page.
    pub name: String,
    pub kind: ControlNetKind,
    /// The files it loads, by their paths in [`Catalog::files`]: one controlnet file.
    pub files: Vec<Use>,
}

/// Whether a `ControlNet` supports multiple control modes via `SetUnionControlNetType` or a single mode.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum ControlNetKind {
    Union { types: Vec<ControlNetType> },
    Single { mode: ControlNetType },
}

/// The control mode a `ControlNet` applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ControlNetType {
    Openpose,
    Depth,
    Normal,
    Canny,
    Lineart,
    Tile,
    Softedge,
}

impl ControlNetType {
    /// The exact `type` input string of ComfyUI's `SetUnionControlNetType` node
    /// (`UNION_CONTROLNET_TYPES` in `comfy_extras/nodes_controlnet.py`).
    #[must_use]
    pub const fn union_name(self) -> &'static str {
        match self {
            Self::Openpose => "openpose",
            Self::Depth => "depth",
            Self::Normal => "normal",
            Self::Canny | Self::Lineart => "canny/lineart/anime_lineart/mlsd",
            Self::Tile => "tile",
            Self::Softedge => "hed/pidi/scribble/ted",
        }
    }
}

impl ControlNetKind {
    /// The kind name serialized to the API: `"union"` or `"single"`.
    #[must_use]
    pub const fn kind_name(&self) -> &'static str {
        match self {
            Self::Union { .. } => "union",
            Self::Single { .. } => "single",
        }
    }

    /// The modes this `ControlNet` supports.
    #[must_use]
    pub fn types(&self) -> Vec<ControlNetType> {
        match self {
            Self::Union { types } => types.clone(),
            Self::Single { mode } => vec![*mode],
        }
    }

    /// Whether this `ControlNet` supports `mode`.
    #[must_use]
    pub fn supports(&self, mode: ControlNetType) -> bool {
        match self {
            Self::Union { types } => types.contains(&mode),
            Self::Single { mode: only } => *only == mode,
        }
    }

    /// The `SetUnionControlNetType.type` value for `mode`, or `None` for single-mode `ControlNets`.
    #[must_use]
    pub const fn union_type(&self, mode: ControlNetType) -> Option<&'static str> {
        match self {
            Self::Union { .. } => Some(mode.union_name()),
            Self::Single { .. } => None,
        }
    }
}

impl ControlNet {
    /// The paths of the files the `ControlNet` cannot be run without that `has` says are not there.
    pub fn missing(&self, has: impl Fn(&str) -> bool) -> Vec<&str> {
        missing(&self.files, has)
    }

    /// The path of its `ControlNet` model file in `models/`.
    #[must_use]
    pub fn file(&self) -> Option<&str> {
        self.files.first().map(|used| used.path.as_str())
    }
}

/// A tool the desk does more with a picture of its shelf by: a model that is not drawn with
/// prompts, run by the nodes of its kind.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    /// Names the tool for good, as an id names a model; no model and no other tool has it.
    pub id: String,
    pub kind: ToolKind,
    /// What the tool is called on the page.
    pub name: String,
    /// The files it loads, by their paths in [`Catalog::files`]: one model file, and those
    /// its kind needs besides.
    pub files: Vec<Use>,
}

/// The kind of a tool: the nodes it is run by, and so what it does and the files it loads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ToolKind {
    /// Kandinsky `ImageSR`: makes a picture twice as large (`KandinskySRModelLoader`,
    /// `KandinskySRUpscale`), with its diffusion model and the FLUX.1 VAE.
    #[serde(rename = "kandinsky-imagesr")]
    KandinskyImageSr,
    /// BEN3: takes the background out of a picture (`BEN3RemoveBackground`), with its model
    /// in `ben3/`.
    Ben3,
    /// SAM 3D Body: extracts a 3D human pose skeleton from a single image.
    #[serde(rename = "sam-3d-body")]
    Sam3dBody,
    /// MiniMini-H3 + 360-degree LoRA: generates a 360-degree turnaround video/frames from a
    /// single image.
    #[serde(rename = "minimini-h3-turnaround")]
    MiniminiH3Turnaround,
    /// VGGT: estimates camera extrinsics/intrinsics, depth, and 3D point cloud from multiview
    /// images.
    #[serde(rename = "vggt-geometry")]
    VggtGeometry,
    /// TRELLIS.2: generates a textured 3D mesh (`.glb`) from single or multiview images.
    #[serde(rename = "trellis2")]
    Trellis2,
    /// `Hunyuan3D`: generates a textured 3D mesh (`.glb`) from single or multiview images.
    #[serde(rename = "hunyuan3d")]
    Hunyuan3d,
    /// `UniRig`: automatic skeleton extraction and skinning for arbitrary 3D character meshes.
    #[serde(rename = "unirig")]
    UniRig,
    /// Make-It-Animatable (MIA): fast Mixamo-compatible humanoid auto-rigging.
    #[serde(rename = "make-it-animatable")]
    MakeItAnimatable,
}

/// What a tool does with a picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    /// Makes it twice as large each way.
    Upscale,
    /// Makes its background transparent.
    Cutout,
    /// Extracts a 3D pose skeleton from a single image.
    PoseExtract,
    /// Generates a 360-degree turnaround video and multiview frames.
    Turnaround,
    /// Estimates cameras, depth, and a 3D point cloud from multiview frames.
    Vggt,
    /// Generates a 3D mesh from single or multiview images.
    Mesh3d,
    /// Automatically rigs a 3D mesh with a humanoid skeleton.
    Rig3d,
}

impl ToolKind {
    #[must_use]
    pub const fn operation(self) -> Operation {
        match self {
            Self::KandinskyImageSr => Operation::Upscale,
            Self::Ben3 => Operation::Cutout,
            Self::Sam3dBody => Operation::PoseExtract,
            Self::MiniminiH3Turnaround => Operation::Turnaround,
            Self::VggtGeometry => Operation::Vggt,
            Self::Trellis2 | Self::Hunyuan3d => Operation::Mesh3d,
            Self::UniRig | Self::MakeItAnimatable => Operation::Rig3d,
        }
    }

    /// The folder of `models/` its model file lies in, as its loader looks for it.
    #[must_use]
    pub const fn model_folder(self) -> &'static str {
        match self {
            Self::KandinskyImageSr | Self::MiniminiH3Turnaround | Self::Trellis2 => {
                "diffusion_models"
            }
            Self::Ben3 => "ben3",
            Self::Sam3dBody => "detection",
            Self::Hunyuan3d => "checkpoints",
            Self::VggtGeometry => "vggt",
            Self::UniRig => "unirig",
            Self::MakeItAnimatable => "make_it_animatable",
        }
    }

    /// The minimum and maximum number of `Role::Model` files a tool of this kind loads.
    #[must_use]
    pub const fn model_count_range(self) -> (usize, usize) {
        match self {
            Self::UniRig => (1, 2),
            _ => (1, 1),
        }
    }

    /// The roles of the files it loads besides its model file (as a multiset; e.g. `Trellis2`
    /// loads a `ClipVision` encoder plus both shape and texture VAEs).
    #[must_use]
    pub const fn more(self) -> &'static [Role] {
        match self {
            Self::KandinskyImageSr => &[Role::Vae],
            Self::MiniminiH3Turnaround => &[Role::Lora, Role::TextEncoder, Role::Vae],
            Self::Trellis2 => &[Role::ClipVision, Role::Vae, Role::Vae],
            Self::Ben3
            | Self::Sam3dBody
            | Self::VggtGeometry
            | Self::Hunyuan3d
            | Self::UniRig
            | Self::MakeItAnimatable => &[],
        }
    }
}

impl Tool {
    /// The paths of the files the tool cannot be run without that `has` says are not there.
    pub fn missing(&self, has: impl Fn(&str) -> bool) -> Vec<&str> {
        missing(&self.files, has)
    }
}

/// A model or a tool as the launcher installs it: by its id, with the files it loads.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Entry<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub files: &'a [Use],
    /// The kind of a tool; none for a model.
    pub tool: Option<ToolKind>,
}

impl<'a> From<&'a Model> for Entry<'a> {
    fn from(model: &'a Model) -> Self {
        Self {
            id: &model.id,
            name: &model.name,
            files: &model.files,
            tool: None,
        }
    }
}

impl<'a> From<&'a Tool> for Entry<'a> {
    fn from(tool: &'a Tool) -> Self {
        Self {
            id: &tool.id,
            name: &tool.name,
            files: &tool.files,
            tool: Some(tool.kind),
        }
    }
}

impl<'a> From<&'a ControlNet> for Entry<'a> {
    fn from(controlnet: &'a ControlNet) -> Self {
        Self {
            id: &controlnet.id,
            name: &controlnet.name,
            files: &controlnet.files,
            tool: None,
        }
    }
}

impl<'a> Entry<'a> {
    /// The paths of the files it cannot do without that `has` says are not there.
    pub fn missing(&self, has: impl Fn(&str) -> bool) -> Vec<&'a str> {
        missing(self.files, has)
    }
}

/// The paths of `files` that are not optional and that `has` says are not there.
fn missing(files: &[Use], has: impl Fn(&str) -> bool) -> Vec<&str> {
    files
        .iter()
        .filter(|file| !file.optional && !has(&file.path))
        .map(|file| file.path.as_str())
        .collect()
}

/// The files of a catalog, refusing a path told twice (a map would keep the last of them).
fn each_once<'de, D>(deserializer: D) -> Result<BTreeMap<String, File>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    struct Files;

    impl<'de> serde::de::Visitor<'de> for Files {
        type Value = BTreeMap<String, File>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
            formatter.write_str("the files by their paths")
        }

        fn visit_map<A>(self, mut map: A) -> Result<Self::Value, A::Error>
        where
            A: serde::de::MapAccess<'de>,
        {
            let mut files = BTreeMap::new();
            while let Some(path) = map.next_key::<String>()? {
                if files.contains_key(&path) {
                    return Err(serde::de::Error::custom(format!(
                        "file `{path}` is there twice"
                    )));
                }
                let file = map.next_value()?;
                files.insert(path, file);
            }
            Ok(files)
        }
    }

    deserializer.deserialize_map(Files)
}

/// A file a model needs: where it is fetched from and how it is known again.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    /// Where the file is fetched from.
    pub url: String,
    /// Its SHA-256, in lowercase hex.
    pub sha256: String,
    /// Its size in bytes.
    pub size: u64,
    pub role: Role,
}

/// What a file is to the model that loads it. Each role has its own folders in `models/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// The model itself: a whole checkpoint, the diffusion model alone, or the model of a tool.
    Model,
    TextEncoder,
    /// A vision encoder loaded by `CLIPVisionLoader` (in `models/clip_vision/`).
    ClipVision,
    Vae,
    Lora,
    /// A tiny autoencoder that decodes a rough picture quickly.
    Taesd,
    /// A `ControlNet` model in `models/controlnet/`.
    #[serde(rename = "controlnet")]
    ControlNet,
}

impl Role {
    /// Every role, in the order a model's files are listed.
    pub const ALL: [Self; 7] = [
        Self::Model,
        Self::TextEncoder,
        Self::ClipVision,
        Self::Vae,
        Self::Lora,
        Self::Taesd,
        Self::ControlNet,
    ];
}

/// The kind of model, which decides how a picture is drawn with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Family {
    Sdxl,
    Anima,
    Krea2,
    MossImage,
    /// `MiniMax` H3-Image: makes and edits pictures, from up to 16 (`MiniMaxH3ImageConditioning`).
    #[serde(rename = "minimax-h3-image")]
    MinimaxH3Image,
    /// P-Image-OSS: makes and edits pictures, from up to 8 (`PH3ImageConditioning`).
    #[serde(rename = "p-h3-image")]
    PH3Image,
    /// Qwen-Image 2.1: makes and edits pictures, from up to 10 (`TextEncodeQwenImage21`).
    #[serde(rename = "qwen-image-2.1")]
    QwenImage21,
    /// Ideogram 4.6: makes and edits pictures, from up to 10 (`Ideogram4Scheduler`,
    /// `Ideogram46Snapback`, optional `Ideogram46MagicPrompt`).
    #[serde(rename = "ideogram-4.6")]
    Ideogram46,
}

impl Family {
    /// Whether its models edit pictures they are given, making finished pictures without a
    /// gacha, or draw gachas from the prompts alone.
    #[must_use]
    pub const fn edits(self) -> bool {
        matches!(
            self,
            Self::MinimaxH3Image | Self::PH3Image | Self::QwenImage21 | Self::Ideogram46
        )
    }
}

/// A model the desk offers.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model {
    /// Names the model for good: lowercase letters, digits, `.`, `-` and `_`.
    pub id: String,
    pub family: Family,
    /// What the model is called on the page.
    pub name: String,
    /// The files it loads, by their paths in [`Catalog::files`].
    pub files: Vec<Use>,
    /// How a finished picture is drawn.
    pub recommended: Settings,
    /// The noise levels it is sampled along, from the first to 0, which take the place of the
    /// steps of a scheduler: only a model that edits pictures has them, and one of
    /// `p-h3-image` always.
    #[serde(default)]
    pub sigmas: Option<Vec<f64>>,
    /// How a quick draft is drawn: a model that edits pictures draws none.
    #[serde(default)]
    pub gacha: Option<Gacha>,
}

/// Where a catalog LoRA file is applied.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LoraTarget {
    /// Applied to the diffusion model weights (`LoraLoaderModelOnly`).
    #[default]
    Model,
    /// Applied only to the text encoder (`LoraLoader` with `strength_model = 0`) for
    /// `Ideogram46MagicPrompt`, leaving the base text encoder untouched for `CLIPTextEncode`.
    MagicPrompt,
}

/// A file as one model loads it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Use {
    /// The path of the file in [`Catalog::files`].
    pub path: String,
    /// Whether the model can be drawn with when the file is not there.
    #[serde(default)]
    pub optional: bool,
    /// How strongly a LoRA is applied (1 when not told). Only a LoRA has one.
    #[serde(default)]
    pub strength: Option<f64>,
    /// Where a LoRA is applied (`model` when omitted; `magic-prompt` for Ideogram 4.6 CLIP LoRA).
    #[serde(default)]
    pub target: Option<LoraTarget>,
}

/// The settings a picture is drawn with.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    pub width: u32,
    pub height: u32,
    pub steps: u32,
    pub cfg: f64,
    /// The name of a ComfyUI sampler, such as `euler`.
    pub sampler: String,
    /// The name of a ComfyUI scheduler, such as `simple`.
    pub scheduler: String,
}

/// How a quick draft is drawn: the first part of the very schedule of the finished picture,
/// whose estimate of the finished picture is the draft. So a draft and its finished picture
/// are one picture, of a distilled model as well (fewer steps of its own would draw another).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Gacha {
    /// The share of the recommended schedule a draft runs, between 0 and 1.
    pub cut: f64,
}

/// The folders of `models/` a file of `role` lies in.
#[must_use]
pub const fn folders(role: Role) -> &'static [&'static str] {
    match role {
        Role::Model => &[
            "checkpoints",
            "diffusion_models",
            "unet",
            "ben3",
            "detection",
            "vggt",
            "unirig",
            "make_it_animatable",
        ],
        Role::TextEncoder => &["text_encoders", "clip"],
        Role::ClipVision => &["clip_vision"],
        Role::Vae => &["vae"],
        Role::Lora => &["loras"],
        Role::Taesd => &["vae_approx"],
        Role::ControlNet => &["controlnet"],
    }
}

/// Reads and checks the catalog in `text`. A document with nothing in it is an empty catalog.
///
/// # Errors
///
/// Tells what in `text` is not a catalog, naming the model or the file it concerns.
pub fn parse(text: &str) -> Result<Catalog, String> {
    let catalog = serde_norway::from_str::<Option<Catalog>>(text)
        .map(Option::unwrap_or_default)
        .map_err(|error| error.to_string())?;
    catalog.check()?;
    Ok(catalog)
}

impl Catalog {
    /// Adds the models and the files of `other`, after those of this one.
    ///
    /// # Errors
    ///
    /// Leaves this catalog as it was when `other` has a model of an id this one has, or a file
    /// at a path where this one has another file.
    pub fn merge(&mut self, other: Self) -> Result<(), String> {
        for (path, file) in &other.files {
            if let Some(known) = self.files.get(path)
                && (known.sha256 != file.sha256
                    || known.size != file.size
                    || known.role != file.role)
            {
                return Err(format!(
                    "file `{path}` is another file than the one of that path before"
                ));
            }
        }
        if let Some(entry) = other.entries().find(|entry| self.entry(entry.id).is_some()) {
            return Err(format!("`{}` is in two catalogs", entry.id));
        }
        if let Some(bundle) = other
            .bundles
            .iter()
            .find(|bundle| self.bundle(&bundle.id).is_some())
        {
            return Err(format!("bundle `{}` is in two catalogs", bundle.id));
        }
        for (path, file) in other.files {
            self.files.entry(path).or_insert(file);
        }
        self.models.extend(other.models);
        self.tools.extend(other.tools);
        self.controlnets.extend(other.controlnets);
        self.bundles.extend(other.bundles);
        Ok(())
    }

    /// The file at `path`, when the catalog has one there.
    #[must_use]
    pub fn file(&self, path: &str) -> Option<&File> {
        self.files.get(path)
    }

    /// The model of `id`, when the catalog has one.
    #[must_use]
    pub fn model(&self, id: &str) -> Option<&Model> {
        self.models.iter().find(|model| model.id == id)
    }

    /// The tool of `id`, when the catalog has one.
    #[must_use]
    pub fn tool(&self, id: &str) -> Option<&Tool> {
        self.tools.iter().find(|tool| tool.id == id)
    }

    /// The `ControlNet` of `id`, when the catalog has one.
    #[must_use]
    pub fn controlnet(&self, id: &str) -> Option<&ControlNet> {
        self.controlnets.iter().find(|cn| cn.id == id)
    }

    /// The bundle of `id`, when the catalog has one.
    #[must_use]
    pub fn bundle(&self, id: &str) -> Option<&Bundle> {
        self.bundles.iter().find(|bundle| bundle.id == id)
    }

    /// The models, then the tools, then the `ControlNets`, as the launcher installs them.
    pub fn entries(&self) -> impl Iterator<Item = Entry<'_>> {
        self.models
            .iter()
            .map(Entry::from)
            .chain(self.tools.iter().map(Entry::from))
            .chain(self.controlnets.iter().map(Entry::from))
    }

    /// The model or the tool of `id`, when the catalog has one.
    #[must_use]
    pub fn entry(&self, id: &str) -> Option<Entry<'_>> {
        self.entries().find(|entry| entry.id == id)
    }

    /// What in the catalog cannot be drawn with or fetched, if anything.
    fn check(&self) -> Result<(), String> {
        for (path, file) in &self.files {
            check_file(path, file).map_err(|error| format!("file `{path}`: {error}"))?;
        }
        let ids: Vec<&str> = self.entries().map(|entry| entry.id).collect();
        if let Some((at, id)) = ids
            .iter()
            .enumerate()
            .find(|(at, id)| ids[..*at].contains(id))
        {
            let what = if at < self.models.len() {
                "model"
            } else if at < self.models.len() + self.tools.len() {
                "tool"
            } else {
                "controlnet"
            };
            return Err(format!("{what} `{id}` is there twice"));
        }
        for model in &self.models {
            self.check_model(model)
                .map_err(|error| format!("model `{}`: {error}", model.id))?;
        }
        for tool in &self.tools {
            self.check_tool(tool)
                .map_err(|error| format!("tool `{}`: {error}", tool.id))?;
        }
        for controlnet in &self.controlnets {
            self.check_controlnet(controlnet)
                .map_err(|error| format!("controlnet `{}`: {error}", controlnet.id))?;
        }
        let bundle_ids: Vec<&str> = self.bundles.iter().map(|b| b.id.as_str()).collect();
        if let Some((_, id)) = bundle_ids
            .iter()
            .enumerate()
            .find(|(at, id)| bundle_ids[..*at].contains(id))
        {
            return Err(format!("bundle `{id}` is there twice"));
        }
        for bundle in &self.bundles {
            self.check_bundle(bundle)
                .map_err(|error| format!("bundle `{}`: {error}", bundle.id))?;
        }
        if let Some(path) = self.files.keys().find(|path| {
            !self
                .entries()
                .any(|entry| entry.files.iter().any(|used| used.path == **path))
        }) {
            return Err(format!("file `{path}`: no model or tool loads it"));
        }
        Ok(())
    }

    /// What in the files `entry` loads is not in the catalog or is loaded twice, if anything;
    /// else the files, each with its description.
    fn loaded<'a>(&'a self, entry: Entry<'a>) -> Result<Vec<(&'a Use, &'a File)>, String> {
        check_id(entry.id)?;
        if entry.name.trim().is_empty() {
            return Err("the name is empty".into());
        }
        let mut loaded = Vec::with_capacity(entry.files.len());
        for (at, used) in entry.files.iter().enumerate() {
            let path = &used.path;
            let file = self
                .file(path)
                .ok_or_else(|| format!("file `{path}` is not in the catalog"))?;
            if entry.files[..at].iter().any(|before| before.path == *path) {
                return Err(format!("file `{path}` is loaded twice"));
            }
            loaded.push((used, file));
        }
        Ok(loaded)
    }

    fn check_bundle(&self, bundle: &Bundle) -> Result<(), String> {
        check_id(&bundle.id)?;
        if bundle.name.trim().is_empty() {
            return Err("the name is empty".into());
        }
        if bundle.entries.is_empty() {
            return Err("a bundle must list at least one entry".into());
        }
        for (at, id) in bundle.entries.iter().enumerate() {
            if self.entry(id).is_none() {
                return Err(format!("entry `{id}` is not in the catalog"));
            }
            if bundle.entries[..at].contains(id) {
                return Err(format!("entry `{id}` is listed twice"));
            }
        }
        for (at, node) in bundle.nodes.iter().enumerate() {
            if node.trim().is_empty() {
                return Err("a node id is empty".into());
            }
            if bundle.nodes[..at].contains(node) {
                return Err(format!("node `{node}` is listed twice"));
            }
        }
        Ok(())
    }

    fn check_controlnet(&self, controlnet: &ControlNet) -> Result<(), String> {
        let loaded = self.loaded(Entry::from(controlnet))?;
        if let ControlNetKind::Union { types } = &controlnet.kind {
            if types.is_empty() {
                return Err("a union controlnet must list at least one type".into());
            }
            if let Some(twice) = types
                .iter()
                .enumerate()
                .find_map(|(at, kind)| types[..at].contains(kind).then_some(kind))
            {
                return Err(format!("type `{twice:?}` is listed twice"));
            }
        }
        let mut count = 0;
        for (used, file) in loaded {
            let path = &used.path;
            if used.optional || used.strength.is_some() || used.target.is_some() {
                return Err(format!(
                    "file `{path}`: a controlnet loads its file as it is: none is optional, has a strength, or has a target"
                ));
            }
            if file.role != Role::ControlNet {
                return Err(format!(
                    "file `{path}`: a controlnet loads only files of role controlnet, not {}",
                    word(file.role)
                ));
            }
            count += 1;
        }
        if count != 1 {
            return Err(format!("it loads {count} controlnet files, not one"));
        }
        Ok(())
    }

    fn check_tool(&self, tool: &Tool) -> Result<(), String> {
        let loaded = self.loaded(Entry::from(tool))?;
        let folder = tool.kind.model_folder();
        let expected_more = tool.kind.more();
        let mut models = 0usize;
        let mut seen_more: Vec<Role> = Vec::new();
        for (used, file) in loaded {
            let path = &used.path;
            if used.optional || used.strength.is_some() || used.target.is_some() {
                return Err(format!(
                    "file `{path}`: a tool loads each of its files, as it is: none is optional, \
                     has a strength, or has a target"
                ));
            }
            match file.role {
                Role::Model if path.starts_with(&format!("{folder}/")) => models += 1,
                Role::Model => {
                    return Err(format!(
                        "file `{path}`: the model file of a tool of its kind lies in {folder}/"
                    ));
                }
                role => {
                    let allowed = expected_more.iter().filter(|&&r| r == role).count();
                    let so_far = seen_more.iter().filter(|&&r| r == role).count();
                    if so_far < allowed {
                        seen_more.push(role);
                    } else {
                        return Err(format!(
                            "file `{path}`: a tool of its kind loads no other file of the role {}",
                            word(role)
                        ));
                    }
                }
            }
        }
        let (min_models, max_models) = tool.kind.model_count_range();
        if models < min_models || models > max_models {
            return Err(format!(
                "it loads {models} model files, expected {min_models}..={max_models}"
            ));
        }
        for role in Role::ALL {
            let needed = expected_more.iter().filter(|&&r| r == role).count();
            let got = seen_more.iter().filter(|&&r| r == role).count();
            if got < needed {
                return Err(format!(
                    "a tool of its kind loads {needed} file(s) of the role {} as well (got {got}; e.g. a VAE for kandinsky-imagesr)",
                    word(role)
                ));
            }
        }
        Ok(())
    }

    fn check_model(&self, model: &Model) -> Result<(), String> {
        let loaded = self.loaded(Entry::from(model))?;
        if let Some((used, _)) = loaded.iter().find(|(used, file)| {
            file.role == Role::Model
                && (used.path.starts_with("ben3/")
                    || used.path.starts_with("detection/")
                    || used.path.starts_with("vggt/")
                    || used.path.starts_with("unirig/")
                    || used.path.starts_with("make_it_animatable/"))
        }) {
            return Err(format!(
                "file `{}`: the model file of a model lies in checkpoints/, diffusion_models/ \
                 or unet/, not a tool folder",
                used.path
            ));
        }
        let mut models = 0;
        let mut magic_prompt_loras = 0;
        for (used, file) in loaded {
            let path = &used.path;
            if file.role == Role::Model {
                if used.optional {
                    return Err("its model file cannot be optional".into());
                }
                models += 1;
            }
            match used.strength {
                Some(_) if file.role != Role::Lora => {
                    return Err(format!("file `{path}` is no LoRA to have a strength"));
                }
                Some(strength) if !strength.is_finite() => {
                    return Err(format!("file `{path}`: the strength is no number"));
                }
                _ => {}
            }
            match used.target {
                Some(_) if file.role != Role::Lora => {
                    return Err(format!("file `{path}` is no LoRA to have a target"));
                }
                Some(LoraTarget::MagicPrompt) if model.family != Family::Ideogram46 => {
                    return Err(format!(
                        "file `{path}`: only ideogram-4.6 loads a magic-prompt LoRA"
                    ));
                }
                Some(LoraTarget::MagicPrompt) => {
                    magic_prompt_loras += 1;
                }
                _ => {}
            }
        }
        if magic_prompt_loras > 1 {
            return Err(format!(
                "it loads {magic_prompt_loras} magic-prompt LoRAs, at most one"
            ));
        }
        if models != 1 {
            return Err(format!("it loads {models} model files, not one"));
        }
        check_settings(&model.recommended)?;
        match (model.family.edits(), model.gacha) {
            (false, None) => return Err("it has no `gacha`".into()),
            (true, Some(_)) => {
                return Err("it edits pictures, and has no `gacha` to draw drafts".into());
            }
            (false, Some(gacha)) if !(gacha.cut > 0.0 && gacha.cut < 1.0) => {
                return Err("the gacha `cut` is a share of the schedule, between 0 and 1".into());
            }
            _ => {}
        }
        match &model.sigmas {
            Some(_) if !model.family.edits() => {
                Err("it draws gachas along its scheduler: it has no `sigmas`".into())
            }
            Some(sigmas) => check_sigmas(sigmas),
            None if model.family == Family::PH3Image => Err(
                "a model of p-h3-image is sampled along its `sigmas`, which are not told".into(),
            ),
            None => Ok(()),
        }
    }
}

/// What in the description of a file at `path` does not hold, if anything.
fn check_file(path: &str, file: &File) -> Result<(), String> {
    let (folder, _) = path
        .split_once('/')
        .ok_or("the path is not in a folder of models/")?;
    if path.contains('\\')
        || path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return Err("the path is not plain folder and file names joined by `/`".into());
    }
    let places = folders(file.role);
    if !places.contains(&folder) {
        return Err(format!(
            "a file of the role {:?} lies in {}",
            file.role,
            places.join(" or ")
        ));
    }
    if file.sha256.len() != 64
        || !file
            .sha256
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("the sha256 is not 64 lowercase hex digits".into());
    }
    if file.size == 0 {
        return Err("the size is 0".into());
    }
    web_checked(&file.url).map_err(|error| format!("the url: {error}"))?;
    Ok(())
}

/// What in `sigmas` cannot be sampled along, if anything.
fn check_sigmas(sigmas: &[f64]) -> Result<(), String> {
    let falling = sigmas.windows(2).all(|pair| pair[0] > pair[1]);
    if sigmas.len() < 2
        || !falling
        || sigmas
            .iter()
            .any(|sigma| !sigma.is_finite() || *sigma < 0.0)
        || sigmas.last() != Some(&0.0)
    {
        return Err("the `sigmas` are not two or more numbers falling to 0".into());
    }
    Ok(())
}

/// What in `settings` cannot draw, if anything.
fn check_settings(settings: &Settings) -> Result<(), String> {
    for (name, side) in [("width", settings.width), ("height", settings.height)] {
        if side == 0 || side % 8 != 0 {
            return Err(format!("the {name} is not a positive multiple of 8"));
        }
    }
    if settings.steps == 0 {
        return Err("the steps are 0".into());
    }
    if !(settings.cfg.is_finite() && settings.cfg > 0.0) {
        return Err("the cfg is not a positive number".into());
    }
    for (name, value) in [
        ("sampler", &settings.sampler),
        ("scheduler", &settings.scheduler),
    ] {
        if value.trim().is_empty() {
            return Err(format!("the {name} is empty"));
        }
    }
    Ok(())
}

impl Model {
    /// The paths of the files the model cannot be drawn without that `has` says are not there.
    pub fn missing(&self, has: impl Fn(&str) -> bool) -> Vec<&str> {
        missing(&self.files, has)
    }

    /// The CLIP-only Magic Prompt LoRA declared for this model (`target: magic-prompt`), if any.
    #[must_use]
    pub fn magic_prompt_lora(&self) -> Option<&Use> {
        self.files
            .iter()
            .find(|used| used.target == Some(LoraTarget::MagicPrompt))
    }
}

/// Refuses an `id` of a model or a tool of other than lowercase letters, digits, `.`, `-` and
/// `_`, from a letter or a digit.
fn check_id(id: &str) -> Result<(), String> {
    let id_char = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "._-".contains(c);
    if id.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && id.chars().all(id_char)
    {
        Ok(())
    } else {
        Err("an id is lowercase letters, digits, `.`, `-` and `_`, from a letter or a digit".into())
    }
}

/// The word a catalog writes `role` by.
const fn word(role: Role) -> &'static str {
    match role {
        Role::Model => "model",
        Role::TextEncoder => "text_encoder",
        Role::ClipVision => "clip_vision",
        Role::Vae => "vae",
        Role::Lora => "lora",
        Role::Taesd => "taesd",
        Role::ControlNet => "controlnet",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const SUM: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    /// A whole catalog of two models of made-up files.
    fn whole() -> String {
        format!(
            "\
files:
  checkpoints/sample-xl.safetensors:
    url: https://example.com/sample-xl.safetensors
    sha256: {SUM}
    size: 6938040674
    role: model
  diffusion_models/sample-turbo.safetensors:
    url: https://example.com/sample-turbo.safetensors
    sha256: {SUM}
    size: 4182230656
    role: model
  text_encoders/sample-te.safetensors:
    url: https://example.com/sample-te.safetensors
    sha256: {SUM}
    size: 1192135096
    role: text_encoder
  vae/sample-vae.safetensors:
    url: https://example.com/sample-vae.safetensors
    sha256: {SUM}
    size: 253806246
    role: vae
  loras/Sample/sample-style.safetensors:
    url: https://example.com/sample-style.safetensors
    sha256: {SUM}
    size: 469291992
    role: lora
models:
  - id: sample-xl
    family: sdxl
    name: Sample XL
    files:
      - path: checkpoints/sample-xl.safetensors
    recommended:
      width: 1024
      height: 1344
      steps: 28
      cfg: 6.0
      sampler: euler_ancestral
      scheduler: normal
    gacha:
      cut: 0.3
  - id: sample-turbo-v1.2
    family: moss-image
    name: Sample Turbo v1.2
    files:
      - path: diffusion_models/sample-turbo.safetensors
      - path: text_encoders/sample-te.safetensors
      - path: vae/sample-vae.safetensors
      - path: loras/Sample/sample-style.safetensors
        strength: 0.7
        optional: true
    recommended:
      width: 1024
      height: 1024
      steps: 8
      cfg: 1
      sampler: euler
      scheduler: simple
    gacha:
      cut: 0.375
"
        )
    }

    /// `whole()` with the first `from` put as `to`.
    fn changed(from: &str, to: &str) -> String {
        let text = whole();
        assert!(text.contains(from), "the catalog has no {from:?}");
        text.replacen(from, to, 1)
    }

    /// Asserts that `text` is refused, with all of `told` in the reason.
    fn refused(text: &str, told: &[&str]) {
        let error = parse(text).expect_err("the catalog was taken");
        for word in told {
            assert!(error.contains(word), "{error:?} does not name {word:?}");
        }
    }

    #[test]
    fn a_whole_catalog_is_read_in_its_order() {
        let catalog = parse(&whole()).unwrap();
        let ids: Vec<_> = catalog.models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["sample-xl", "sample-turbo-v1.2"]);
        let turbo = &catalog.models[1];
        assert_eq!(turbo.family, Family::MossImage);
        assert_eq!(turbo.gacha, Some(Gacha { cut: 0.375 }));
        assert_eq!(catalog.models[0].gacha, Some(Gacha { cut: 0.3 }));
        assert_eq!(turbo.sigmas, None);
        assert_eq!(
            turbo.recommended,
            Settings {
                width: 1024,
                height: 1024,
                steps: 8,
                cfg: 1.0,
                sampler: "euler".into(),
                scheduler: "simple".into(),
            }
        );
        assert_eq!(
            turbo.files[3],
            Use {
                path: "loras/Sample/sample-style.safetensors".into(),
                optional: true,
                strength: Some(0.7),
                target: None,
            }
        );
        let te = catalog.file("text_encoders/sample-te.safetensors").unwrap();
        assert_eq!((te.role, te.size), (Role::TextEncoder, 1_192_135_096));
    }

    #[test]
    fn an_empty_document_is_an_empty_catalog() {
        for text in ["", "# nothing yet\n", "{}\n", "models: []\n"] {
            assert_eq!(parse(text), Ok(Catalog::default()), "{text:?}");
        }
    }

    #[test]
    fn each_family_is_known_by_its_name_and_no_other() {
        for (name, family) in [
            ("sdxl", Family::Sdxl),
            ("anima", Family::Anima),
            ("krea2", Family::Krea2),
            ("moss-image", Family::MossImage),
        ] {
            let catalog = parse(&changed("family: sdxl", &format!("family: {name}"))).unwrap();
            assert_eq!(catalog.models[0].family, family, "{name}");
        }
        refused(&changed("family: sdxl", "family: flux"), &["flux"]);
        refused(&changed("family: sdxl", "family: SDXL"), &["SDXL"]);
    }

    /// `whole()` with its second model one of the edit family `family`, which has no gacha,
    /// with `sigmas` written down.
    fn edits(family: &str, sigmas: &str) -> String {
        changed("    family: moss-image", &format!("    family: {family}"))
            .replacen("    gacha:\n      cut: 0.375\n", "", 1)
            .replacen(
                "    recommended:\n      width: 1024\n      height: 1024",
                &format!("{sigmas}    recommended:\n      width: 1024\n      height: 1024"),
                1,
            )
    }

    #[test]
    fn a_model_of_an_edit_family_has_no_gacha_and_may_write_its_sigmas_down() {
        const SIGMAS: &str = "    sigmas: [1.0, 0.8, 0.5, 0]\n";
        for (name, family) in [
            ("minimax-h3-image", Family::MinimaxH3Image),
            ("p-h3-image", Family::PH3Image),
            ("qwen-image-2.1", Family::QwenImage21),
            ("ideogram-4.6", Family::Ideogram46),
        ] {
            let catalog = parse(&edits(name, SIGMAS)).unwrap();
            let model = &catalog.models[1];
            assert_eq!((model.family, model.gacha), (family, None), "{name}");
            assert!(family.edits(), "{name}");
            assert_eq!(
                model.sigmas.as_deref(),
                Some(&[1.0, 0.8, 0.5, 0.0][..]),
                "{name}"
            );
        }
        for family in [
            Family::Sdxl,
            Family::Anima,
            Family::Krea2,
            Family::MossImage,
        ] {
            assert!(!family.edits(), "{family:?}");
        }
        assert_eq!(
            parse(&edits("qwen-image-2.1", "")).unwrap().models[1].sigmas,
            None
        );
        refused(&edits("p-h3-image", ""), &["sample-turbo-v1.2", "sigmas"]);
        refused(
            &changed("    gacha:\n      cut: 0.375\n", ""),
            &["sample-turbo-v1.2", "gacha"],
        );
        refused(
            &changed("    family: moss-image", "    family: minimax-h3-image"),
            &["sample-turbo-v1.2", "gacha"],
        );
        for wrong in [
            "[1.0, 0.8, 0.9, 0]",
            "[1.0, 0.5]",
            "[0]",
            "[]",
            "[1.0, -0.5, 0]",
        ] {
            let text = edits("p-h3-image", &format!("    sigmas: {wrong}\n"));
            refused(&text, &["sample-turbo-v1.2", "sigmas"]);
        }
        let drawn = changed(
            "    gacha:\n      cut: 0.375\n",
            &format!("    gacha:\n      cut: 0.375\n{SIGMAS}"),
        );
        refused(&drawn, &["sample-turbo-v1.2", "sigmas"]);
    }

    #[test]
    fn a_model_id_twice_is_refused_naming_it() {
        refused(
            &changed("id: sample-turbo-v1.2", "id: sample-xl"),
            &["sample-xl", "twice"],
        );
    }

    #[test]
    fn a_file_told_twice_is_refused_naming_it() {
        let file = format!(
            "  vae/sample-vae.safetensors:\n    url: https://example.com/x\n    sha256: {SUM}\n    size: 1\n    role: vae\n"
        );
        refused(
            &changed("files:\n", &format!("files:\n{file}")),
            &["vae/sample-vae.safetensors", "twice"],
        );
    }

    #[test]
    fn an_id_of_other_than_lowercase_letters_digits_and_dots_dashes_underscores_is_refused() {
        for id in [
            "Sample-XL",
            "sample xl",
            "",
            "-sample",
            "sample/xl",
            "サンプル",
        ] {
            refused(&changed("id: sample-xl", &format!("id: {id:?}")), &["id"]);
        }
    }

    #[test]
    fn a_required_item_left_out_is_refused_naming_it() {
        for item in [
            "    url: https://example.com/sample-te.safetensors\n",
            "    sha256: ",
            "    size: 1192135096\n",
            "    role: text_encoder\n",
            "  - id: sample-xl\n",
            "    family: sdxl\n",
            "    name: Sample XL\n",
            "      width: 1024\n",
            "      steps: 28\n",
            "      cfg: 6.0\n",
            "      sampler: euler_ancestral\n",
            "      scheduler: normal\n",
        ] {
            let text = whole();
            let start = text.find(item).expect(item);
            let end = start + text[start..].find('\n').unwrap() + 1;
            let mut cut = text.clone();
            cut.replace_range(start..end, "");
            // the first item of a model starts its entry in the list
            let cut = cut.replace("models:\n    family", "models:\n  - family");
            let name = item.trim().trim_start_matches("- ");
            let name = &name[..name.find(':').unwrap()];
            refused(&cut, &[&format!("missing field `{name}`")]);
        }
        for block in ["    recommended:\n", "    gacha:\n", "    files:\n"] {
            let text = whole();
            let start = text.find(block).unwrap();
            let mut end = start + block.len();
            while text[end..].starts_with("      ") {
                end += text[end..].find('\n').unwrap() + 1;
            }
            let mut cut = text.clone();
            cut.replace_range(start..end, "");
            let name = block.trim().trim_end_matches(':');
            // a model that edits pictures has no gacha: one that draws them is told it lacks one
            let told = if name == "gacha" {
                "it has no `gacha`".to_owned()
            } else {
                format!("missing field `{name}`")
            };
            refused(&cut, &[&told]);
        }
    }

    #[test]
    fn an_item_it_does_not_know_is_refused_naming_it() {
        refused(
            &changed("    role: vae\n", "    role: vae\n    licence: free\n"),
            &["licence"],
        );
        refused(
            &changed("      cut: 0.3\n", "      cut: 0.3\n      seed: 1\n"),
            &["seed"],
        );
        refused(&changed("models:\n", "version: 1\nmodels:\n"), &["version"]);
    }

    #[test]
    fn a_sha256_of_other_than_64_lowercase_hex_digits_is_refused_naming_the_file() {
        for sum in [
            &SUM[1..],
            &format!("{SUM}0"),
            &SUM.to_uppercase(),
            &format!("{}g", &SUM[1..]),
            "",
        ] {
            let text = whole().replacen(
                &format!("sha256: {SUM}\n    size: 253806246"),
                &format!("sha256: {sum:?}\n    size: 253806246"),
                1,
            );
            refused(&text, &["vae/sample-vae.safetensors", "sha256"]);
        }
    }

    #[test]
    fn a_file_of_no_size_or_of_an_address_not_on_the_web_is_refused() {
        refused(
            &changed("size: 253806246", "size: 0"),
            &["vae/sample-vae.safetensors", "size"],
        );
        for url in [
            "ftp://example.com/vae",
            "example.com/vae",
            "/srv/vae.safetensors",
        ] {
            refused(
                &changed(
                    "url: https://example.com/sample-vae.safetensors",
                    &format!("url: {url}"),
                ),
                &["vae/sample-vae.safetensors", "url"],
            );
        }
    }

    #[test]
    fn a_path_outside_the_folders_of_its_role_is_refused_naming_it() {
        for path in [
            "loras/sample-vae.safetensors",
            "sample-vae.safetensors",
            "/vae/sample-vae.safetensors",
            "vae/../sample-vae.safetensors",
            "vae/./sample-vae.safetensors",
            "vae//sample-vae.safetensors",
            "vae\\sample-vae.safetensors",
            "C:/vae/sample-vae.safetensors",
            "vae/",
        ] {
            let text = whole().replace("vae/sample-vae.safetensors", path);
            refused(&text, &[path]);
        }
    }

    #[test]
    fn each_role_lies_in_its_own_folders() {
        for (role, path) in [
            ("model", "checkpoints/a.safetensors"),
            ("model", "diffusion_models/a.gguf"),
            ("model", "unet/a.safetensors"),
            ("text_encoder", "text_encoders/a.safetensors"),
            ("text_encoder", "clip/a.safetensors"),
            ("vae", "vae/a.safetensors"),
            ("lora", "loras/Sub/a.safetensors"),
            ("taesd", "vae_approx/taesdxl_decoder.safetensors"),
        ] {
            let text = if role == "model" {
                whole().replace("diffusion_models/sample-turbo.safetensors", path)
            } else {
                whole()
                    .replace("vae/sample-vae.safetensors", path)
                    .replace("role: vae", &format!("role: {role}"))
            };
            assert!(parse(&text).is_ok(), "{role} {path}: {:?}", parse(&text));
        }
    }

    #[test]
    fn a_file_a_model_loads_has_to_be_in_the_catalog_and_be_loaded_once() {
        refused(
            &changed(
                "      - path: vae/sample-vae.safetensors\n",
                "      - path: vae/other-vae.safetensors\n",
            ),
            &["sample-turbo-v1.2", "vae/other-vae.safetensors"],
        );
        refused(
            &changed(
                "      - path: vae/sample-vae.safetensors\n",
                "      - path: vae/sample-vae.safetensors\n      - path: vae/sample-vae.safetensors\n",
            ),
            &["sample-turbo-v1.2", "vae/sample-vae.safetensors", "twice"],
        );
    }

    #[test]
    fn a_file_no_model_loads_is_refused_naming_it() {
        refused(
            &changed("      - path: vae/sample-vae.safetensors\n", ""),
            &["vae/sample-vae.safetensors", "no model"],
        );
    }

    #[test]
    fn a_model_loads_exactly_one_model_file_and_cannot_do_without_it() {
        refused(
            &changed("      - path: diffusion_models/sample-turbo.safetensors\n", "")
                .replace(
                    &format!("  diffusion_models/sample-turbo.safetensors:\n    url: https://example.com/sample-turbo.safetensors\n    sha256: {SUM}\n    size: 4182230656\n    role: model\n"),
                    "",
                ),
            &["sample-turbo-v1.2", "model file"],
        );
        refused(
            &changed(
                "      - path: diffusion_models/sample-turbo.safetensors\n",
                "      - path: diffusion_models/sample-turbo.safetensors\n      - path: checkpoints/sample-xl.safetensors\n",
            ),
            &["sample-turbo-v1.2", "model file"],
        );
        refused(
            &changed(
                "      - path: diffusion_models/sample-turbo.safetensors\n",
                "      - path: diffusion_models/sample-turbo.safetensors\n        optional: true\n",
            ),
            &["sample-turbo-v1.2", "model file"],
        );
    }

    #[test]
    fn only_a_lora_has_a_strength_and_it_is_a_number() {
        refused(
            &changed(
                "      - path: vae/sample-vae.safetensors\n",
                "      - path: vae/sample-vae.safetensors\n        strength: 0.5\n",
            ),
            &[
                "sample-turbo-v1.2",
                "vae/sample-vae.safetensors",
                "strength",
            ],
        );
        refused(
            &changed("strength: 0.7", "strength: .nan"),
            &["sample-turbo-v1.2", "strength"],
        );
    }

    #[test]
    fn settings_that_cannot_draw_are_refused_naming_the_model() {
        for (from, to, told) in [
            ("width: 1024", "width: 0", "width"),
            ("height: 1344", "height: 1340", "height"),
            ("steps: 28", "steps: 0", "steps"),
            ("cfg: 6.0", "cfg: 0", "cfg"),
            ("cfg: 6.0", "cfg: -1", "cfg"),
            ("cfg: 6.0", "cfg: .inf", "cfg"),
            ("sampler: euler_ancestral", "sampler: ''", "sampler"),
            ("scheduler: normal", "scheduler: ' '", "scheduler"),
            ("name: Sample XL", "name: ''", "name"),
        ] {
            refused(&changed(from, to), &["sample-xl", told]);
        }
    }

    #[test]
    fn a_draft_is_a_share_of_the_schedule_of_the_finished_picture_and_nothing_else() {
        for (to, told) in [
            ("      cut: 0\n", "gacha"),
            ("      cut: 1\n", "gacha"),
            ("      cut: 1.5\n", "gacha"),
            ("      cut: .nan\n", "gacha"),
            // a distilled model is cut as well: fewer steps would draw another picture
            ("      steps: 4\n", "steps"),
            ("      cut: 0.3\n      steps: 4\n", "steps"),
        ] {
            refused(&changed("      cut: 0.3\n", to), &[told]);
        }
        refused(
            &changed("    gacha:\n      cut: 0.3\n", "    gacha: {}\n"),
            &["cut"],
        );
        refused(
            &changed("      cut: 0.375\n", "      cut: 1.0\n"),
            &["sample-turbo-v1.2", "gacha"],
        );
    }

    #[test]
    fn missing_tells_the_required_files_that_are_not_there() {
        let catalog = parse(&whole()).unwrap();
        let turbo = &catalog.models[1];
        assert_eq!(
            turbo.missing(|path| path.starts_with("diffusion_models/")),
            [
                "text_encoders/sample-te.safetensors",
                "vae/sample-vae.safetensors"
            ]
        );
        // an optional file is never missing
        assert!(turbo.missing(|path| !path.starts_with("loras/")).is_empty());
        assert_eq!(
            catalog.models[0].missing(|_| false),
            ["checkpoints/sample-xl.safetensors"]
        );
    }

    /// A catalog of one model, `id`, loading `vae/sample-vae.safetensors` of `sum` and a
    /// checkpoint of its own.
    fn other(id: &str, sum: &str) -> Catalog {
        parse(&format!(
            "\
files:
  checkpoints/{id}.safetensors:
    url: https://example.org/{id}.safetensors
    sha256: {SUM}
    size: 100
    role: model
  vae/sample-vae.safetensors:
    url: https://mirror.example.org/sample-vae.safetensors
    sha256: {sum}
    size: 253806246
    role: vae
models:
  - id: {id}
    family: sdxl
    name: Other
    files:
      - path: checkpoints/{id}.safetensors
      - path: vae/sample-vae.safetensors
    recommended: {{width: 1024, height: 1024, steps: 20, cfg: 5, sampler: euler, scheduler: normal}}
    gacha: {{cut: 0.25}}
"
        ))
        .unwrap()
    }

    #[test]
    fn a_merged_catalog_offers_the_models_of_the_other_after_its_own() {
        let mut catalog = parse(&whole()).unwrap();
        catalog.merge(other("extra", SUM)).unwrap();
        let ids: Vec<_> = catalog.models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["sample-xl", "sample-turbo-v1.2", "extra"]);
        assert!(catalog.file("checkpoints/extra.safetensors").is_some());
        // the same file from elsewhere is the one already known
        assert_eq!(
            catalog.file("vae/sample-vae.safetensors").unwrap().url,
            "https://example.com/sample-vae.safetensors"
        );
    }

    #[test]
    fn a_merge_that_would_clash_is_refused_and_changes_nothing() {
        let before = parse(&whole()).unwrap();
        let mut catalog = before.clone();
        let error = catalog.merge(other("sample-xl", SUM)).unwrap_err();
        assert!(error.contains("sample-xl"), "{error}");
        assert_eq!(catalog, before);

        let mut changed_sum = SUM.to_owned();
        changed_sum.replace_range(..1, "f");
        let error = catalog.merge(other("extra", &changed_sum)).unwrap_err();
        assert!(error.contains("vae/sample-vae.safetensors"), "{error}");
        assert_eq!(catalog, before);
    }

    /// `whole()` with an upscaler and a background remover, each `tools` line put as written.
    fn tooled(tools: &str) -> String {
        format!(
            "{}  diffusion_models/sample-sr.safetensors:
    url: https://example.com/sample-sr.safetensors
    sha256: {SUM}
    size: 10250310160
    role: model
  ben3/sample-ben3.pth:
    url: https://example.com/sample-ben3.pth
    sha256: {SUM}
    size: 464534494
    role: model
{}tools:
{tools}",
            whole().split("models:\n").next().unwrap(),
            whole()
                .split_once("models:\n")
                .map(|(_, models)| format!("models:\n{models}"))
                .unwrap(),
        )
    }

    const TOOLS: &str = "  - id: sample-sr
    kind: kandinsky-imagesr
    name: Sample SR
    files:
      - path: diffusion_models/sample-sr.safetensors
      - path: vae/sample-vae.safetensors
  - id: sample-ben3
    kind: ben3
    name: Sample BEN3
    files:
      - path: ben3/sample-ben3.pth
";

    #[test]
    fn a_tool_is_read_with_the_files_it_loads_and_what_it_does() {
        let catalog = parse(&tooled(TOOLS)).unwrap();
        let ids: Vec<_> = catalog.tools.iter().map(|tool| tool.id.as_str()).collect();
        assert_eq!(ids, ["sample-sr", "sample-ben3"]);
        let upscaler = catalog.tool("sample-sr").unwrap();
        assert_eq!(upscaler.kind, ToolKind::KandinskyImageSr);
        assert_eq!(upscaler.kind.operation(), Operation::Upscale);
        assert_eq!(upscaler.name, "Sample SR");
        assert_eq!(upscaler.files.len(), 2);
        let remover = catalog.tool("sample-ben3").unwrap();
        assert_eq!(remover.kind.operation(), Operation::Cutout);
        assert_eq!(
            remover.missing(|path| path != "ben3/sample-ben3.pth"),
            ["ben3/sample-ben3.pth"]
        );
        assert!(catalog.model("sample-sr").is_none(), "a tool is no model");
        // the launcher installs both alike
        let entries: Vec<_> = catalog.entries().map(|entry| entry.id).collect();
        assert_eq!(
            entries,
            ["sample-xl", "sample-turbo-v1.2", "sample-sr", "sample-ben3"]
        );
        let entry = catalog.entry("sample-ben3").unwrap();
        assert_eq!((entry.name, entry.files.len()), ("Sample BEN3", 1));
        assert_eq!(entry.tool, Some(ToolKind::Ben3));
        assert_eq!(catalog.entry("sample-xl").unwrap().tool, None);
    }

    #[test]
    fn a_tool_loads_the_files_its_nodes_take_and_no_other() {
        let tool = |kind: &str, files: &[&str]| {
            let mut text = format!("  - id: odd\n    kind: {kind}\n    name: Odd\n    files:\n");
            for path in files {
                text = text + "      - path: " + path + "\n";
            }
            tooled(&format!("{TOOLS}{text}"))
        };
        let sr = "diffusion_models/sample-sr.safetensors";
        let vae = "vae/sample-vae.safetensors";
        let ben3 = "ben3/sample-ben3.pth";
        refused(&tool("kandinsky-imagesr", &[sr]), &["`odd`", "VAE"]);
        refused(&tool("kandinsky-imagesr", &[vae]), &["`odd`", "model file"]);
        refused(
            &tool("kandinsky-imagesr", &[ben3, vae]),
            &["`odd`", "diffusion_models"],
        );
        refused(
            &tool(
                "kandinsky-imagesr",
                &[sr, vae, "text_encoders/sample-te.safetensors"],
            ),
            &["`odd`", "text_encoder"],
        );
        refused(&tool("ben3", &[sr]), &["`odd`", "ben3/"]);
        refused(&tool("ben3", &[ben3, vae]), &["`odd`", "vae"]);
        refused(&tool("ben3", &[ben3, ben3]), &["`odd`", "twice"]);
        refused(
            &tool("ben3", &["ben3/elsewhere.pth"]),
            &["`odd`", "not in the catalog"],
        );
        refused(&tool("upscaler", &[ben3]), &["upscaler"]);
        refused(
            &tooled(&TOOLS.replace(
                "      - path: ben3/sample-ben3.pth\n",
                "      - path: ben3/sample-ben3.pth\n        optional: true\n",
            )),
            &["`sample-ben3`", "optional"],
        );
        refused(
            &tooled(&TOOLS.replace("name: Sample BEN3", "name: ' '")),
            &["`sample-ben3`", "name"],
        );
        refused(
            &tooled(&TOOLS.replace("id: sample-ben3", "id: Sample BEN3")),
            &["Sample BEN3", "lowercase"],
        );
    }

    #[test]
    fn a_tool_and_a_model_do_not_share_an_id() {
        refused(
            &tooled(&TOOLS.replace("id: sample-ben3", "id: sample-xl")),
            &["sample-xl", "twice"],
        );
        refused(&tooled(&format!("{TOOLS}{TOOLS}")), &["sample-sr", "twice"]);
    }

    #[test]
    fn a_file_a_tool_alone_loads_is_loaded_and_one_nothing_loads_is_refused() {
        assert!(parse(&tooled(TOOLS)).is_ok());
        refused(
            &tooled(TOOLS.split("  - id: sample-ben3").next().unwrap()),
            &["ben3/sample-ben3.pth", "no model or tool loads it"],
        );
    }

    #[test]
    fn a_model_file_of_a_model_lies_where_its_loaders_look() {
        refused(
            &tooled(TOOLS).replace(
                "      - path: checkpoints/sample-xl.safetensors\n",
                "      - path: ben3/sample-ben3.pth\n",
            ),
            &["sample-xl", "ben3/"],
        );
    }

    #[test]
    fn a_merged_catalog_offers_the_tools_of_the_other_after_its_own() {
        // the tools of another catalog of the same files, without its models
        let tools_of = |text: &str| Catalog {
            models: Vec::new(),
            ..parse(text).unwrap()
        };
        let mut catalog = parse(&tooled(TOOLS)).unwrap();
        catalog
            .merge(tools_of(&tooled(
                &TOOLS.replace("id: sample-", "id: other-"),
            )))
            .unwrap();
        let ids: Vec<_> = catalog.tools.iter().map(|tool| tool.id.as_str()).collect();
        assert_eq!(ids, ["sample-sr", "sample-ben3", "other-sr", "other-ben3"]);
        let before = catalog.clone();
        let error = catalog.merge(tools_of(&tooled(TOOLS))).unwrap_err();
        assert!(error.contains("sample-sr"), "{error}");
        assert_eq!(catalog, before);
    }

    #[test]
    fn an_address_on_the_web_is_http_or_https_with_more_after_it() {
        for text in ["http://127.0.0.1:8188", "https://example.com/models.yaml"] {
            assert!(is_web(text), "{text}");
        }
        for text in [
            "https://",
            "http://",
            "ftp://example.com/a",
            "models.yaml",
            "/srv/a.yaml",
            "",
        ] {
            assert!(!is_web(text), "{text}");
        }
    }

    #[test]
    fn what_is_fetched_from_the_web_comes_over_https_or_from_this_machine() {
        for url in [
            "https://example.com/models.yaml",
            "https://example.com:8443/a.safetensors",
            "http://127.0.0.1:8080/models.yaml",
            "http://localhost/models.yaml",
            "http://[::1]:8080/a",
        ] {
            assert_eq!(web_checked(url), Ok(()), "{url}");
        }
        for url in [
            "http://example.com/models.yaml",
            "http://192.168.1.10:8080/models.yaml",
            "http://127.0.0.1.evil.example/a",
            "http://localhost.evil.example/a",
            "http://user@127.0.0.1@evil.example/a",
            "ftp://example.com/a",
        ] {
            let told = web_checked(url).unwrap_err();
            assert!(told.contains("https"), "{url}: {told}");
        }
    }

    #[test]
    fn a_file_of_a_catalog_fetched_over_http_from_another_machine_is_refused() {
        let catalog = whole().replacen("url: https://", "url: http://", 1);
        let told = parse(&catalog).unwrap_err();
        assert!(told.contains("https"), "{told}");
    }

    #[test]
    fn a_catalog_is_from_the_web_by_its_address_or_else_a_file_beside_the_settings() {
        let folder = Path::new("/etc/image-desk");
        for (entry, source) in [
            ("extra.yaml", Source::File(folder.join("extra.yaml"))),
            (
                "more/models.yaml",
                Source::File(folder.join("more/models.yaml")),
            ),
            ("/srv/models.yaml", Source::File("/srv/models.yaml".into())),
            (
                "https://example.com/models.yaml",
                Source::Web("https://example.com/models.yaml".into()),
            ),
            (
                "http://127.0.0.1:8080/models.yaml",
                Source::Web("http://127.0.0.1:8080/models.yaml".into()),
            ),
            // a scheme alone is no address
            ("https://", Source::File(folder.join("https://"))),
        ] {
            assert_eq!(Source::of(entry, folder), source, "{entry}");
        }
        assert_eq!(
            Source::of("https://example.com/models.yaml", folder).to_string(),
            "https://example.com/models.yaml"
        );
        assert_eq!(
            Source::of("/srv/models.yaml", folder).to_string(),
            "/srv/models.yaml"
        );
    }

    #[test]
    fn controlnet_role_and_union_single_yaml_parse() {
        assert!(Role::ALL.contains(&Role::ControlNet));
        assert_eq!(folders(Role::ControlNet), &["controlnet"]);
        assert_eq!(ControlNetType::Openpose.union_name(), "openpose");
        assert_eq!(ControlNetType::Depth.union_name(), "depth");
        assert_eq!(ControlNetType::Normal.union_name(), "normal");
        assert_eq!(
            ControlNetType::Canny.union_name(),
            "canny/lineart/anime_lineart/mlsd"
        );
        assert_eq!(
            ControlNetType::Lineart.union_name(),
            "canny/lineart/anime_lineart/mlsd"
        );
        assert_eq!(ControlNetType::Tile.union_name(), "tile");
        assert_eq!(
            ControlNetType::Softedge.union_name(),
            "hed/pidi/scribble/ted"
        );

        let yaml = format!(
            "\
files:
  controlnet/union-promax.safetensors:
    url: https://example.com/union-promax.safetensors
    sha256: {SUM}
    size: 2500000000
    role: controlnet
  controlnet/noobai-openpose.safetensors:
    url: https://example.com/noobai-openpose.safetensors
    sha256: {SUM}
    size: 1200000000
    role: controlnet
controlnets:
  - id: sdxl-union-promax
    family: sdxl
    name: SDXL Union ProMax
    kind:
      type: union
      types: [openpose, depth, normal, canny, lineart, tile, softedge]
    files:
      - path: controlnet/union-promax.safetensors
  - id: noobai-openpose
    family: sdxl
    name: NoobAI OpenPose
    kind:
      type: single
      mode: openpose
    files:
      - path: controlnet/noobai-openpose.safetensors
"
        );
        let catalog = parse(&yaml).unwrap();
        assert_eq!(catalog.controlnets.len(), 2);
        let union = catalog.controlnet("sdxl-union-promax").unwrap();
        assert_eq!(union.family, Family::Sdxl);
        assert_eq!(union.kind.kind_name(), "union");
        assert!(union.kind.supports(ControlNetType::Openpose));
        assert!(union.kind.supports(ControlNetType::Depth));
        assert_eq!(
            union.kind.union_type(ControlNetType::Normal),
            Some("normal")
        );
        assert_eq!(
            union.kind.union_type(ControlNetType::Canny),
            Some("canny/lineart/anime_lineart/mlsd")
        );
        assert_eq!(
            union.kind.union_type(ControlNetType::Lineart),
            Some("canny/lineart/anime_lineart/mlsd")
        );
        assert_eq!(
            union.kind.union_type(ControlNetType::Softedge),
            Some("hed/pidi/scribble/ted")
        );
        let single = catalog.controlnet("noobai-openpose").unwrap();
        assert_eq!(single.kind.kind_name(), "single");
        assert!(single.kind.supports(ControlNetType::Openpose));
        assert!(!single.kind.supports(ControlNetType::Depth));
        assert_eq!(single.kind.union_type(ControlNetType::Openpose), None);
    }

    #[test]
    fn controlnet_validation_rejects_empty_union_or_wrong_role() {
        let empty_union = format!(
            "\
files:
  controlnet/u.safetensors: {{url: https://example.com/u, sha256: {SUM}, size: 1, role: controlnet}}
controlnets:
  - id: u
    family: sdxl
    name: U
    kind:
      type: union
      types: []
    files:
      - path: controlnet/u.safetensors
"
        );
        assert!(parse(&empty_union).is_err());

        let wrong_role = format!(
            "\
files:
  vae/v.safetensors: {{url: https://example.com/v, sha256: {SUM}, size: 1, role: vae}}
controlnets:
  - id: u
    family: sdxl
    name: U
    kind:
      type: single
      mode: depth
    files:
      - path: vae/v.safetensors
"
        );
        assert!(parse(&wrong_role).is_err());
    }

    fn pose_and_3d_catalog_yaml() -> String {
        format!(
            "\
files:
  controlnet/union-promax.safetensors: {{url: https://example.com/union.safetensors, sha256: {SUM}, size: 2513342408, role: controlnet}}
  controlnet/noobai-openpose.safetensors: {{url: https://example.com/openpose.safetensors, sha256: {SUM}, size: 2502140008, role: controlnet}}
  controlnet/noobai-depth.safetensors: {{url: https://example.com/depth.safetensors, sha256: {SUM}, size: 2502139136, role: controlnet}}
  detection/sam_3d_body_dinov3_bf16.safetensors: {{url: https://example.com/sam3d.safetensors, sha256: {SUM}, size: 2830737652, role: model}}
  diffusion_models/minimini-h3-fl2va-svdq-v1.0.safetensors: {{url: https://example.com/h3.safetensors, sha256: {SUM}, size: 9971432872, role: model}}
  loras/minimax_h3_flf2v_lora_v1.safetensors: {{url: https://example.com/h3lora.safetensors, sha256: {SUM}, size: 155111424, role: lora}}
  text_encoders/qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors: {{url: https://example.com/qwen3vl.safetensors, sha256: {SUM}, size: 15687142551, role: text_encoder}}
  vae/minimax_h3_video_vae_fp16.safetensors: {{url: https://example.com/h3vae.safetensors, sha256: {SUM}, size: 5207808496, role: vae}}
  vggt/vggt_1b.safetensors: {{url: https://example.com/vggt.safetensors, sha256: {SUM}, size: 5026367224, role: model}}
  diffusion_models/trellis_2_int8_convrot.safetensors: {{url: https://example.com/trellis2.safetensors, sha256: {SUM}, size: 5253048192, role: model}}
  clip_vision/dino_v3_L_naf_fp32.safetensors: {{url: https://example.com/dinov3.safetensors, sha256: {SUM}, size: 1215214176, role: clip_vision}}
  vae/trellis_2_shape_vae_bf16.safetensors: {{url: https://example.com/t2shape.safetensors, sha256: {SUM}, size: 1095844024, role: vae}}
  vae/trellis_2_texture_vae_bf16.safetensors: {{url: https://example.com/t2tex.safetensors, sha256: {SUM}, size: 948461364, role: vae}}
  checkpoints/hunyuan3d-dit-v2-mv-turbo_fp16.safetensors: {{url: https://example.com/hunyuan3d.safetensors, sha256: {SUM}, size: 4930777530, role: model}}
  unirig/skeleton.safetensors: {{url: https://example.com/unirig-skel.safetensors, sha256: {SUM}, size: 1440598432, role: model}}
  unirig/skin.safetensors: {{url: https://example.com/unirig-skin.safetensors, sha256: {SUM}, size: 1458123556, role: model}}
  make_it_animatable/joints.pth: {{url: https://example.com/mia.pth, sha256: {SUM}, size: 424693381, role: model}}
controlnets:
  - {{id: sdxl-union-promax, family: sdxl, name: SDXL Union ProMax, kind: {{type: union, types: [openpose, depth, normal, canny, lineart, tile, softedge]}}, files: [{{path: controlnet/union-promax.safetensors}}]}}
  - {{id: noobai-openpose, family: sdxl, name: NoobAI OpenPose, kind: {{type: single, mode: openpose}}, files: [{{path: controlnet/noobai-openpose.safetensors}}]}}
  - {{id: noobai-depth, family: sdxl, name: NoobAI Depth, kind: {{type: single, mode: depth}}, files: [{{path: controlnet/noobai-depth.safetensors}}]}}
tools:
  - {{id: sam-3d-body, kind: sam-3d-body, name: SAM 3D Body, files: [{{path: detection/sam_3d_body_dinov3_bf16.safetensors}}]}}
  - id: minimini-h3-turnaround
    kind: minimini-h3-turnaround
    name: MiniMini-H3 360°
    files:
      - path: diffusion_models/minimini-h3-fl2va-svdq-v1.0.safetensors
      - path: loras/minimax_h3_flf2v_lora_v1.safetensors
      - path: text_encoders/qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors
      - path: vae/minimax_h3_video_vae_fp16.safetensors
  - {{id: vggt-1b, kind: vggt-geometry, name: VGGT 1B, files: [{{path: vggt/vggt_1b.safetensors}}]}}
  - id: trellis2
    kind: trellis2
    name: TRELLIS.2
    files:
      - path: diffusion_models/trellis_2_int8_convrot.safetensors
      - path: clip_vision/dino_v3_L_naf_fp32.safetensors
      - path: vae/trellis_2_shape_vae_bf16.safetensors
      - path: vae/trellis_2_texture_vae_bf16.safetensors
  - {{id: hunyuan3d-2mv, kind: hunyuan3d, name: Hunyuan3D 2-MV Turbo, files: [{{path: checkpoints/hunyuan3d-dit-v2-mv-turbo_fp16.safetensors}}]}}
  - {{id: unirig, kind: unirig, name: UniRig, files: [{{path: unirig/skeleton.safetensors}}, {{path: unirig/skin.safetensors}}]}}
  - {{id: make-it-animatable, kind: make-it-animatable, name: Make-It-Animatable, files: [{{path: make_it_animatable/joints.pth}}]}}
bundles:
  - id: illustrious-pose
    name: Illustrious ポーズ制御セット
    summary: SDXL / Illustrious 向けの ControlNet 一式
    entries: [sdxl-union-promax, noobai-openpose, noobai-depth]
  - id: pose-extract-3d
    name: 3D ポーズ抽出セット
    summary: 1 枚絵から 3D 骨格を抽出
    entries: [sam-3d-body]
  - id: character-3d-studio
    name: 3D モデル生成セット
    entries: [minimini-h3-turnaround, trellis2, hunyuan3d-2mv]
    nodes: [ComfyUI-OrbitX2V]
"
        )
    }

    #[test]
    fn bundles_parse_validate_and_merge_with_controlnets_and_tools() {
        let catalog = parse(&pose_and_3d_catalog_yaml()).unwrap();
        assert_eq!(catalog.bundles.len(), 3);
        let pose = catalog.bundle("illustrious-pose").unwrap();
        assert_eq!(pose.entries.len(), 3);
        assert!(pose.nodes.is_empty());
        // ControlNets are resolved via the common Entry view.
        assert!(catalog.entry("sdxl-union-promax").is_some());
        assert_eq!(catalog.bundle("character-3d-studio").unwrap().summary, "");

        // Merging combines bundles and rejects duplicate bundle IDs.
        let mut base = parse(&whole()).unwrap();
        base.merge(catalog.clone()).unwrap();
        assert_eq!(base.bundles.len(), 3);
        let err = base.merge(catalog).unwrap_err();
        assert!(err.contains("sam-3d-body"), "{err}");
    }

    #[test]
    fn bundles_reject_duplicate_ids_unknown_entries_and_empty_fields() {
        let base = format!(
            "\
files:
  controlnet/u.safetensors: {{url: https://example.com/u, sha256: {SUM}, size: 1, role: controlnet}}
controlnets:
  - id: cn-a
    family: sdxl
    name: CN A
    kind: {{type: single, mode: openpose}}
    files: [{{path: controlnet/u.safetensors}}]
"
        );
        // Duplicate bundle id
        refused(
            &format!(
                "{base}bundles:\n  - {{id: dup, name: A, entries: [cn-a]}}\n  - {{id: dup, name: B, entries: [cn-a]}}\n"
            ),
            &["dup", "twice"],
        );
        // Unknown entry id
        refused(
            &format!("{base}bundles:\n  - {{id: b, name: B, entries: [missing-id]}}\n"),
            &["missing-id"],
        );
        // Duplicate entry id inside a bundle
        refused(
            &format!("{base}bundles:\n  - {{id: b, name: B, entries: [cn-a, cn-a]}}\n"),
            &["cn-a", "twice"],
        );
        // Empty entries
        refused(
            &format!("{base}bundles:\n  - {{id: b, name: B, entries: []}}\n"),
            &["b", "entry"],
        );
        // Empty name
        refused(
            &format!("{base}bundles:\n  - {{id: b, name: '   ', entries: [cn-a]}}\n"),
            &["b", "name"],
        );
        // Duplicate node id
        refused(
            &format!(
                "{base}bundles:\n  - {{id: b, name: B, entries: [cn-a], nodes: [NodeA, NodeA]}}\n"
            ),
            &["NodeA", "twice"],
        );
        // Empty node id
        refused(
            &format!("{base}bundles:\n  - {{id: b, name: B, entries: [cn-a], nodes: ['']}}\n"),
            &["b", "node"],
        );
        // Merge duplicate bundle id with distinct entries
        let mut left = parse(&format!(
            "{base}bundles:\n  - {{id: shared-bundle, name: A, entries: [cn-a]}}\n"
        ))
        .unwrap();
        let right = parse(&format!(
            "\
files:
  controlnet/v.safetensors: {{url: https://example.com/v, sha256: {SUM}, size: 1, role: controlnet}}
controlnets:
  - id: cn-b
    family: sdxl
    name: CN B
    kind: {{type: single, mode: depth}}
    files: [{{path: controlnet/v.safetensors}}]
bundles:
  - {{id: shared-bundle, name: B, entries: [cn-b]}}
"
        ))
        .unwrap();
        let err = left.merge(right).unwrap_err();
        assert!(err.contains("shared-bundle"), "{err}");
    }

    #[test]
    fn ideogram_46_separates_diffusion_and_magic_prompt_loras_and_rejects_invalid_targets() {
        let base = format!(
            "\
files:
  diffusion_models/ideogram-4.6.safetensors: {{url: https://example.com/m, sha256: {SUM}, size: 1, role: model}}
  text_encoders/qwen3vl.safetensors: {{url: https://example.com/te, sha256: {SUM}, size: 1, role: text_encoder}}
  vae/flux2-vae.safetensors: {{url: https://example.com/vae, sha256: {SUM}, size: 1, role: vae}}
  loras/Ideogram-4.6/realism.safetensors: {{url: https://example.com/r, sha256: {SUM}, size: 1, role: lora}}
  loras/Ideogram-4.6/turbo.safetensors: {{url: https://example.com/t, sha256: {SUM}, size: 1, role: lora}}
  loras/Ideogram-4.6/magic.safetensors: {{url: https://example.com/mp, sha256: {SUM}, size: 1, role: lora}}
models:
  - id: ideogram-4.6-realism-turbotime
    family: ideogram-4.6
    name: Ideogram 4.6 Realism TurboTime
    files:
      - path: diffusion_models/ideogram-4.6.safetensors
      - path: text_encoders/qwen3vl.safetensors
      - path: vae/flux2-vae.safetensors
      - path: loras/Ideogram-4.6/realism.safetensors
        strength: 0.75
      - path: loras/Ideogram-4.6/turbo.safetensors
        strength: 1.0
        target: model
      - path: loras/Ideogram-4.6/magic.safetensors
        target: magic-prompt
    recommended: {{width: 1024, height: 1024, steps: 4, cfg: 1, sampler: euler, scheduler: simple}}
"
        );
        let catalog = parse(&base).unwrap();
        let model = catalog.model("ideogram-4.6-realism-turbotime").unwrap();
        assert_eq!(model.family, Family::Ideogram46);
        assert!(model.family.edits());
        let mp = model.magic_prompt_lora().expect("magic prompt LoRA");
        assert_eq!(mp.path, "loras/Ideogram-4.6/magic.safetensors");
        assert_eq!(mp.target, Some(LoraTarget::MagicPrompt));
        assert_eq!(model.files[3].target, None);
        assert_eq!(model.files[4].target, Some(LoraTarget::Model));

        // Non-LoRA file with target is rejected
        refused(
            &base.replacen(
                "      - path: vae/flux2-vae.safetensors\n",
                "      - path: vae/flux2-vae.safetensors\n        target: magic-prompt\n",
                1,
            ),
            &["flux2-vae.safetensors", "no LoRA"],
        );
        // Magic-prompt LoRA on another family is rejected
        refused(
            &base.replacen("family: ideogram-4.6", "family: qwen-image-2.1", 1),
            &["magic-prompt", "ideogram-4.6"],
        );
        // More than one magic-prompt LoRA is rejected
        refused(
            &base.replacen("target: model", "target: magic-prompt", 1),
            &["magic-prompt LoRAs"],
        );
    }
}
