//! What a gacha is asked for with, and what it is drawn from: the model, the prompts and the
//! settings the catalog recommended when it was asked for, which its finished pictures are
//! drawn with as well, whatever the catalog says by then.
use image_desk_catalog::{
    Catalog, ControlNetType, Family, Gacha, Model, Operation, Settings, Tool,
};
use serde::{Deserialize, Serialize};

/// The largest seed: the largest whole number a page's JavaScript holds exactly.
pub const SEED_MAX: u64 = (1 << 53) - 1;
/// The most candidates one gacha draws.
pub const COUNT_MAX: u32 = 100;
/// Maximum `ControlNet` slots per order.
pub const CONTROLNET_MAX: usize = 4;
/// The sides a picture may have, in pixels, and what they are a multiple of.
pub const SIDE_MIN: u32 = 256;
pub const SIDE_MAX: u32 = 2048;
pub const SIDE_STEP: u32 = 16;

/// A `ControlNet` slot attached to an SDXL gacha or img2img order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlNetSlot {
    /// `ControlNet` id from the catalog.
    pub controlnet: String,
    /// Control mode (e.g. `openpose`, `depth`).
    pub mode: ControlNetType,
    /// Control image id from `control_images`.
    pub image_id: i64,
    /// Conditioning strength in `0.0..=2.0`.
    pub strength: f64,
    /// Start percent in `0.0..1.0` (strictly less than `end_percent`).
    pub start_percent: f64,
    /// End percent in `(start_percent..=1.0]`.
    pub end_percent: f64,
}

const fn default_true() -> bool {
    true
}

/// A gacha as it is asked for.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Asked {
    /// The id of a model of the catalogs.
    pub model: String,
    pub positive: String,
    #[serde(default)]
    pub negative: String,
    /// The size of the pictures: what the catalog recommends for the model when not told.
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    /// How many candidates to draw, each of its own seed.
    pub count: u32,
    /// The seed of the first candidate; the others follow it one by one. Chosen by the desk
    /// when not told.
    #[serde(default)]
    pub seed: Option<u64>,
    /// Optional `ControlNet` guidance slots (SDXL only, up to 4).
    #[serde(default)]
    pub controlnets: Vec<ControlNetSlot>,
    /// Optional saved 3D pose id whose auxiliary tags are appended on SDXL runs.
    #[serde(default)]
    pub pose_id: Option<i64>,
    /// Whether to automatically append the linked pose's auxiliary tags (default `true`).
    #[serde(default = "default_true")]
    pub apply_pose_tags: bool,
    /// Optional sampling step count override (`1..=150`), falling back to the model's recommended value.
    #[serde(default)]
    pub steps: Option<u32>,
    /// Optional classifier-free guidance override (`1.0..=30.0`), falling back to the model's recommended value.
    #[serde(default)]
    pub cfg: Option<f64>,
}

/// Optional family-specific parameters recorded on an edit order or template when non-default
/// values are chosen (Ideogram 4.6's Magic Prompt and Snapback switches; both default to `true`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditOptions {
    /// Whether `Ideogram46MagicPrompt` rewrites the prompt (`None` = default `true`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub magic_prompt: Option<bool>,
    /// Whether `Ideogram46Snapback` preserves unedited pixels (`None` = default `true`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapback: Option<bool>,
}

impl EditOptions {
    /// Normalizes explicit options for `family`: only `Ideogram46` keeps non-default (`false`)
    /// values; `None`, `Some(true)`, and non-Ideogram families normalize to empty defaults.
    #[must_use]
    pub const fn normalized(
        family: Family,
        magic_prompt: Option<bool>,
        snapback: Option<bool>,
    ) -> Self {
        if !matches!(family, Family::Ideogram46) {
            return Self {
                magic_prompt: None,
                snapback: None,
            };
        }
        Self {
            magic_prompt: match magic_prompt {
                Some(false) => Some(false),
                _ => None,
            },
            snapback: match snapback {
                Some(false) => Some(false),
                _ => None,
            },
        }
    }

    /// Whether all edit parameters use their built-in defaults.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.magic_prompt.is_none() && self.snapback.is_none()
    }

    /// Whether Magic Prompt is enabled (defaults to `true`).
    #[must_use]
    pub const fn use_magic_prompt(&self) -> bool {
        !matches!(self.magic_prompt, Some(false))
    }

    /// Whether Snapback is enabled (defaults to `true`).
    #[must_use]
    pub const fn use_snapback(&self) -> bool {
        !matches!(self.snapback, Some(false))
    }
}

/// An edit as it is asked for: a model that edits pictures makes `count` finished pictures
/// from the pictures of the shelf `inputs`, the first of them the one it edits, as `prompt`
/// tells it; without inputs, from the words alone.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditAsked {
    pub model: String,
    /// The ids of finished pictures, in the order the prompt counts them (`<Picture 1>`, ...).
    #[serde(default)]
    pub inputs: Vec<i64>,
    pub prompt: String,
    /// The size of the pictures: with inputs, its area, in the shape of the first.
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    pub count: u32,
    #[serde(default)]
    pub seed: Option<u64>,
    /// Optional Ideogram 4.6 Magic Prompt toggle (default `true`).
    #[serde(default)]
    pub magic_prompt: Option<bool>,
    /// Optional Ideogram 4.6 Snapback toggle (default `true`).
    #[serde(default)]
    pub snapback: Option<bool>,
}

/// An inpaint as it is asked for: a model of SDXL draws the finished picture `picture` again
/// where `mask` paints, as the prompts tell, `count` times.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InpaintAsked {
    pub picture: i64,
    /// A PNG of the size of the picture, white where it is drawn again: a data URL or base64.
    pub mask: String,
    pub model: String,
    pub positive: String,
    #[serde(default)]
    pub negative: String,
    /// How strongly what the mask paints is drawn again, from above 0 to 1.
    #[serde(default)]
    pub strength: Option<f64>,
    pub count: u32,
    #[serde(default)]
    pub seed: Option<u64>,
}

/// An image-to-image (img2img) order: a model of SDXL redraws the finished picture `picture`
/// at `denoise` strength, `count` times.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Img2ImgAsked {
    pub picture: i64,
    pub model: String,
    pub positive: String,
    #[serde(default)]
    pub negative: String,
    /// Denoise strength in `0.05..=1.0`.
    pub denoise: f64,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    pub count: u32,
    #[serde(default)]
    pub seed: Option<u64>,
    #[serde(default)]
    pub steps: Option<u32>,
    #[serde(default)]
    pub cfg: Option<f64>,
    #[serde(default)]
    pub sampler: Option<String>,
    #[serde(default)]
    pub scheduler: Option<String>,
    /// Optional `ControlNet` guidance slots (SDXL only, up to 4).
    #[serde(default)]
    pub controlnets: Vec<ControlNetSlot>,
    /// Optional saved 3D pose id whose auxiliary tags are appended on SDXL runs.
    #[serde(default)]
    pub pose_id: Option<i64>,
    /// Whether to automatically append the linked pose's auxiliary tags (default `true`).
    #[serde(default = "default_true")]
    pub apply_pose_tags: bool,
}

/// Background fill mode for BEN3 foreground extraction (`BEN3RemoveBackground`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CutoutBackground {
    #[default]
    Transparent,
    White,
    Black,
    Green,
}

impl CutoutBackground {
    /// The string literal passed to ComfyUI's `BEN3RemoveBackground` `background` input.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Transparent => "transparent",
            Self::White => "white",
            Self::Black => "black",
            Self::Green => "green",
        }
    }
}

/// Optional parameters recorded on a tool order when non-default values are chosen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub background: Option<CutoutBackground>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creativity: Option<u32>,
}

impl ToolOptions {
    /// Whether all tool parameters use their built-in defaults.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.background.is_none() && self.scale.is_none() && self.creativity.is_none()
    }
}

/// The work of a tool as it is asked for: a tool that does it (an upscale, a cutout) makes one
/// finished picture of the finished picture `picture`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolAsked {
    pub picture: i64,
    /// The id of a tool of the catalogs: the first that does the work, of those whose files
    /// ComfyUI has, when it is not told.
    #[serde(default)]
    pub tool: Option<String>,
    /// Optional background fill for `cutout` (`transparent` default, `white`, `black`, `green`).
    #[serde(default)]
    pub background: Option<CutoutBackground>,
    /// Optional upscale factor for `upscale` (`2` default or `4`).
    #[serde(default)]
    pub scale: Option<u32>,
    /// Optional Kandinsky `ImageSR` creativity preset (`0..=8`, `4` default).
    #[serde(default)]
    pub creativity: Option<u32>,
}

/// How strongly an inpaint draws again when it is not told: enough to change a face, not so
/// much that what is drawn forgets the picture.
pub const INPAINT_STRENGTH: f64 = 0.75;

/// The most finished pictures one edit makes.
pub const EDIT_COUNT_MAX: u32 = 16;
/// The grid the sides of a picture of an edit model lie on, in pixels.
const EDIT_GRID: u32 = 32;

/// How many pictures a model of `family` takes at most, as its makers give it: none for one
/// that draws gachas.
#[must_use]
pub const fn most_pictures(family: Family) -> usize {
    match family {
        Family::MinimaxH3Image => 16,
        Family::PH3Image => 8,
        Family::QwenImage21 | Family::Ideogram46 => 10,
        Family::Sdxl | Family::Anima | Family::Krea2 | Family::MossImage => 0,
    }
}

/// The side of the largest square a model of `family` makes, in pixels: what its makers give
/// as its largest picture (16, 8 and 4 megapixels). Its pictures are of that area at most.
const fn largest_side(family: Family) -> u32 {
    match family {
        Family::MinimaxH3Image | Family::Ideogram46 => 4096,
        Family::PH3Image => 2912,
        Family::QwenImage21 => 2048,
        Family::Sdxl | Family::Anima | Family::Krea2 | Family::MossImage => SIDE_MAX,
    }
}

/// Maximum aspect ratio (`long / short`) for `Family::Ideogram46`.
const IDEOGRAM46_MAX_ASPECT: u64 = 6;

/// The size of the pictures an edit model of `family` makes. With a first picture: its shape,
/// at its own area or the one `asked` (each on the grid), brought within the largest the
/// family makes. From words alone: the size `asked`, or the one `recommended`.
///
/// # Errors
///
/// Tells why the size `asked` cannot be made.
pub fn size(
    family: Family,
    first: Option<(u32, u32)>,
    asked: Option<(u32, u32)>,
    recommended: (u32, u32),
) -> Result<(u32, u32), String> {
    let side = u64::from(largest_side(family));
    let most = side * side;
    if let Some((width, height)) = asked {
        for (name, length) in [("width", width), ("height", height)] {
            if length < SIDE_MIN || !length.is_multiple_of(EDIT_GRID) {
                return Err(format!(
                    "{name}: {length} is not a multiple of {EDIT_GRID} of at least {SIDE_MIN}"
                ));
            }
            if family == Family::Ideogram46 && u64::from(length) > side {
                return Err(format!(
                    "{name}: {length} exceeds the maximum side {side} of ideogram-4.6"
                ));
            }
        }
        if u64::from(width) * u64::from(height) > most {
            return Err(format!(
                "width: {width}x{height} is larger than a model of {} makes, {side}x{side}",
                crate::loras::store::word(family)
            ));
        }
        if family == Family::Ideogram46
            && u64::from(width.max(height)) > u64::from(width.min(height)) * IDEOGRAM46_MAX_ASPECT
        {
            return Err(format!(
                "width: {width}x{height} exceeds the {IDEOGRAM46_MAX_ASPECT}:1 aspect ratio limit of ideogram-4.6"
            ));
        }
    }
    let Some((width, height)) = first else {
        return Ok(asked.unwrap_or(recommended));
    };
    let grid = u64::from(EDIT_GRID);
    if family == Family::Ideogram46 {
        let (mut wide, mut high) = (u64::from(width), u64::from(height).max(1));
        if let Some((aw, ah)) = asked {
            let area = (u64::from(aw) * u64::from(ah)).min(most);
            let along = |of: u64, by: u64| (area * of / by.max(1)).isqrt();
            (wide, high) = (along(wide, high), along(high, wide));
        }
        // Cap both area and individual side to 4096 while preserving aspect ratio.
        if wide > side || high > side {
            let longest = wide.max(high);
            wide = wide * side / longest;
            high = high * side / longest;
        }
        // Floor to 32px grid so `Ideogram46Snapback` recognizes `(h // 32 * 32, w // 32 * 32)`
        // and restores the exact original dimensions.
        let floor_grid = |length: u64| ((length / grid) * grid).clamp(u64::from(SIDE_MIN), side);
        let (mut w, mut h) = (floor_grid(wide), floor_grid(high));
        if w > h * IDEOGRAM46_MAX_ASPECT {
            w = ((h * IDEOGRAM46_MAX_ASPECT) / grid) * grid;
        } else if h > w * IDEOGRAM46_MAX_ASPECT {
            h = ((w * IDEOGRAM46_MAX_ASPECT) / grid) * grid;
        }
        let fits =
            |length: u64| u32::try_from(length).map_err(|_| "the picture is too large".to_owned());
        return Ok((fits(w)?, fits(h)?));
    }
    let area = asked
        .map_or(u64::from(width) * u64::from(height), |(w, h)| {
            u64::from(w) * u64::from(h)
        })
        .min(most);
    // the sides of that area in that shape, before they are put on the grid
    let (wide, high) = (u64::from(width), u64::from(height).max(1));
    let along = |of: u64, by: u64| (area * of / by.max(1)).isqrt();
    let (wide, high) = (along(wide, high), along(high, wide));
    let on_grid = |length: u64, up: u64| (((length + up) / grid) * grid).max(grid);
    let (mut w, mut h) = (on_grid(wide, grid / 2), on_grid(high, grid / 2));
    if w * h > most {
        (w, h) = (on_grid(wide, 0), on_grid(high, 0));
    }
    let fits =
        |length: u64| u32::try_from(length).map_err(|_| "the picture is too large".to_owned());
    Ok((fits(w)?, fits(h)?))
}

/// What the pictures of a gacha and the finished pictures of its candidates are drawn from,
/// or the finished pictures of an edit, or the picture a tool made of one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Recipe {
    /// The id of the model, or of the tool.
    pub model: String,
    /// The family of the model: a tool has none.
    pub family: Option<Family>,
    /// The prompts as they were written.
    pub positive: String,
    pub negative: String,
    /// The prompts as the family of the model was sent them.
    pub sent: Prompts,
    /// The LoRAs the prompts name, which the model is drawn with.
    pub loras: Vec<Used>,
    pub settings: Settings,
    /// How a draft is drawn: an edit draws none.
    pub gacha: Option<Gacha>,
    /// The finished pictures an edit makes its pictures from, the first the one it edits.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<i64>,
    /// How strongly an inpaint or img2img redraws its input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strength: Option<f64>,
    /// Whether a strength-based SDXL edit uses an inpaint mask (`true`) or full-frame img2img (`false`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub masked: Option<bool>,
    /// What a tool did to its one input: the work of a tool has it, and no prompts, no LoRAs
    /// and none of the settings but its size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<Operation>,
    /// Optional custom parameters for a tool run (cutout background, upscale scale/creativity).
    #[serde(default, skip_serializing_if = "ToolOptions::is_empty")]
    pub tool_options: ToolOptions,
    /// Optional family-specific edit parameters (e.g. Ideogram 4.6 Magic Prompt / Snapback).
    #[serde(default, skip_serializing_if = "EditOptions::is_empty")]
    pub edit_options: EditOptions,
    /// `ControlNet` guidance slots applied to SDXL gacha / final / img2img orders.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub controlnets: Vec<ControlNetSlot>,
}

/// What a job has `ComfyUI` hold: the models of a family, or a tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holds {
    Family(Family),
    Tool(Operation),
}

impl Recipe {
    /// What its job has `ComfyUI` hold.
    #[must_use]
    pub fn holds(&self) -> Option<Holds> {
        self.tool
            .map(Holds::Tool)
            .or_else(|| self.family.map(Holds::Family))
    }

    /// The files in `models/` a gacha of `model` is drawn with: those of the model, then those
    /// of its LoRAs.
    pub fn files<'a>(&'a self, model: &'a Model) -> impl Iterator<Item = &'a str> {
        model
            .files
            .iter()
            .map(|file| file.path.as_str())
            .chain(self.loras.iter().map(|lora| lora.file.as_str()))
    }

    /// The files in `models/` drawn with, including any `ControlNet` model files in `catalog`.
    #[must_use]
    pub fn all_files<'a>(&'a self, model: &'a Model, catalog: &'a Catalog) -> Vec<&'a str> {
        let mut files: Vec<&'a str> = self.files(model).collect();
        for slot in &self.controlnets {
            if let Some(path) = catalog
                .controlnet(&slot.controlnet)
                .and_then(image_desk_catalog::ControlNet::file)
                && !files.contains(&path)
            {
                files.push(path);
            }
        }
        files
    }

    /// The files a gacha of `model` must be drawn with that `has` says `ComfyUI` lacks.
    #[must_use]
    pub fn missing<'a>(&'a self, model: &'a Model, has: impl Fn(&str) -> bool) -> Vec<&'a str> {
        let mut missing = model.missing(&has);
        missing.extend(
            self.loras
                .iter()
                .map(|lora| lora.file.as_str())
                .filter(|file| !has(file)),
        );
        missing
    }

    /// The files (model, LoRAs, and `ControlNets`) that `has` says `ComfyUI` lacks.
    #[must_use]
    pub fn missing_all<'a>(
        &'a self,
        model: &'a Model,
        catalog: &'a Catalog,
        has: impl Fn(&str) -> bool,
    ) -> Vec<&'a str> {
        let mut missing = self.missing(model, &has);
        for slot in &self.controlnets {
            if let Some(path) = catalog
                .controlnet(&slot.controlnet)
                .and_then(image_desk_catalog::ControlNet::file)
                && !has(path)
                && !missing.contains(&path)
            {
                missing.push(path);
            }
        }
        missing
    }
}

/// A LoRA a gacha is drawn with: its name, its file in the models folder of ComfyUI, and the
/// strength it is drawn at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Used {
    pub name: String,
    pub file: String,
    pub strength: f64,
}

/// A prompt as a family of models is sent it, and the LoRAs it names.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rendered {
    pub text: String,
    pub loras: Vec<Used>,
}

/// A positive and a negative prompt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prompts {
    pub positive: String,
    pub negative: String,
}

/// The recipe of the gacha `asked` and the seeds of its candidates, by `catalog`; `random`
/// chooses the first seed when it is not told, and `render` writes a prompt as a family of
/// models is sent it.
///
/// # Errors
///
/// Tells what of `asked` cannot be drawn, or why a prompt could not be written.
pub fn gacha(
    catalog: &Catalog,
    asked: Asked,
    random: u64,
    render: &dyn Fn(&str, Family) -> Result<Rendered, String>,
) -> Result<(Recipe, Vec<u64>), String> {
    let model = catalog
        .model(&asked.model)
        .ok_or_else(|| format!("model: there is no model `{}` in the catalogs", asked.model))?;
    let Some(cut) = model.gacha else {
        return Err(format!(
            "model: `{}` edits pictures and draws no drafts: ask for an edit (/api/edits)",
            model.id
        ));
    };
    if asked.positive.trim().is_empty() {
        return Err("positive: the prompt is empty".into());
    }
    crate::prompt::checked("positive", &asked.positive)?;
    crate::prompt::checked("negative", &asked.negative)?;
    if !(1..=COUNT_MAX).contains(&asked.count) {
        return Err(format!(
            "count: {} is not from 1 to {COUNT_MAX}",
            asked.count
        ));
    }
    let side = |name: &str, side: u32| {
        if (SIDE_MIN..=SIDE_MAX).contains(&side) && side.is_multiple_of(SIDE_STEP) {
            Ok(side)
        } else {
            Err(format!(
                "{name}: {side} is not a multiple of {SIDE_STEP} from {SIDE_MIN} to {SIDE_MAX}"
            ))
        }
    };
    let recommended = &model.recommended;
    let steps = match asked.steps {
        None => recommended.steps,
        Some(s) if (1..=150).contains(&s) => s,
        Some(s) => return Err(format!("steps: {s} is not from 1 to 150")),
    };
    let cfg = match asked.cfg {
        None => recommended.cfg,
        Some(c) if c.is_finite() && (1.0..=30.0).contains(&c) => c,
        Some(c) => return Err(format!("cfg: {c} is not from 1.0 to 30.0")),
    };
    let settings = Settings {
        width: side("width", asked.width.unwrap_or(recommended.width))?,
        height: side("height", asked.height.unwrap_or(recommended.height))?,
        steps,
        cfg,
        ..recommended.clone()
    };
    let seeds = seeds(asked.count, asked.seed, random)?;
    validate_controlnets(catalog, model.family, &asked.controlnets)?;
    let (sent, loras) = rendered(&asked.positive, &asked.negative, model.family, render)?;
    let recipe = Recipe {
        model: model.id.clone(),
        family: Some(model.family),
        positive: asked.positive,
        negative: asked.negative,
        sent,
        loras,
        settings,
        gacha: Some(cut),
        inputs: Vec::new(),
        strength: None,
        masked: None,
        tool: None,
        tool_options: ToolOptions::default(),
        edit_options: EditOptions::default(),
        controlnets: asked.controlnets,
    };
    Ok((recipe, seeds))
}

/// Validates `ControlNet` slots against `catalog` and `family`.
///
/// # Errors
///
/// Explains which slot or parameter is invalid.
pub fn validate_controlnets(
    catalog: &Catalog,
    family: Family,
    slots: &[ControlNetSlot],
) -> Result<(), String> {
    if slots.is_empty() {
        return Ok(());
    }
    if family != Family::Sdxl {
        return Err(format!(
            "controlnets: only sdxl models support ControlNet, not {}",
            crate::loras::store::word(family)
        ));
    }
    if slots.len() > CONTROLNET_MAX {
        return Err(format!(
            "controlnets: at most {CONTROLNET_MAX} slots are allowed, not {}",
            slots.len()
        ));
    }
    for (idx, slot) in slots.iter().enumerate() {
        let label = format!("controlnets[{idx}]");
        let cn = catalog.controlnet(&slot.controlnet).ok_or_else(|| {
            format!(
                "{label}.controlnet: there is no controlnet `{}` in the catalogs",
                slot.controlnet
            )
        })?;
        if cn.family != Family::Sdxl {
            return Err(format!(
                "{label}.controlnet: `{}` is not of sdxl",
                slot.controlnet
            ));
        }
        if !cn.kind.supports(slot.mode) {
            return Err(format!(
                "{label}.mode: `{}` does not support mode `{:?}`",
                slot.controlnet, slot.mode
            ));
        }
        if slot.image_id <= 0 {
            return Err(format!("{label}.image_id: must be a positive id"));
        }
        if !(slot.strength.is_finite() && (0.0..=2.0).contains(&slot.strength)) {
            return Err(format!(
                "{label}.strength: {} is not from 0.0 to 2.0",
                slot.strength
            ));
        }
        if !(slot.start_percent.is_finite()
            && slot.end_percent.is_finite()
            && slot.start_percent >= 0.0
            && slot.end_percent <= 1.0
            && slot.start_percent < slot.end_percent)
        {
            return Err(format!(
                "{label}: start_percent ({}) and end_percent ({}) must satisfy 0.0 <= start < end <= 1.0",
                slot.start_percent, slot.end_percent
            ));
        }
    }
    Ok(())
}

/// The recipe of the inpaint `asked` of a picture of `size` and the seeds of its pictures, by
/// `catalog`; `random` chooses the first seed when it is not told, and `render` writes a prompt
/// as SDXL is sent it. The mask is checked apart.
///
/// # Errors
///
/// Tells what of `asked` cannot be drawn, or why a prompt could not be written.
pub fn inpaint(
    catalog: &Catalog,
    asked: InpaintAsked,
    random: u64,
    render: &dyn Fn(&str, Family) -> Result<Rendered, String>,
    size: (u32, u32),
) -> Result<(Recipe, Vec<u64>), String> {
    let model = catalog
        .model(&asked.model)
        .ok_or_else(|| format!("model: there is no model `{}` in the catalogs", asked.model))?;
    if model.family != Family::Sdxl {
        return Err(format!(
            "model: `{}` is of {}, and an inpaint is drawn by a model of sdxl",
            model.id,
            crate::loras::store::word(model.family)
        ));
    }
    let strength = asked.strength.unwrap_or(INPAINT_STRENGTH);
    if !(strength > 0.0 && strength <= 1.0) {
        return Err(format!("strength: {strength} is not above 0 and at most 1"));
    }
    if !(1..=EDIT_COUNT_MAX).contains(&asked.count) {
        return Err(format!(
            "count: {} is not from 1 to {EDIT_COUNT_MAX}",
            asked.count
        ));
    }
    if asked.positive.trim().is_empty() {
        return Err("positive: the prompt is empty".into());
    }
    crate::prompt::checked("positive", &asked.positive)?;
    crate::prompt::checked("negative", &asked.negative)?;
    let seeds = seeds(asked.count, asked.seed, random)?;
    let (sent, loras) = rendered(&asked.positive, &asked.negative, model.family, render)?;
    let recipe = Recipe {
        model: model.id.clone(),
        family: Some(model.family),
        positive: asked.positive,
        negative: asked.negative,
        sent,
        loras,
        settings: Settings {
            width: size.0,
            height: size.1,
            ..model.recommended.clone()
        },
        gacha: None,
        inputs: vec![asked.picture],
        strength: Some(strength),
        masked: Some(true),
        tool: None,
        tool_options: ToolOptions::default(),
        edit_options: EditOptions::default(),
        controlnets: Vec::new(),
    };
    Ok((recipe, seeds))
}

/// Minimum denoise strength for img2img.
pub const IMG2IMG_DENOISE_MIN: f64 = 0.05;
/// Grid alignment for img2img dimensions (VAE latent factor).
const IMG2IMG_GRID: u32 = 8;

/// The recipe of the SDXL img2img `asked` of a picture of `source_size` and the seeds of its
/// pictures, by `catalog`.
///
/// # Errors
///
/// Tells what of `asked` cannot be drawn, or why a prompt could not be written.
pub fn img2img(
    catalog: &Catalog,
    asked: Img2ImgAsked,
    random: u64,
    render: &dyn Fn(&str, Family) -> Result<Rendered, String>,
    source_size: (u32, u32),
) -> Result<(Recipe, Vec<u64>), String> {
    let model = catalog
        .model(&asked.model)
        .ok_or_else(|| format!("model: there is no model `{}` in the catalogs", asked.model))?;
    if model.family != Family::Sdxl {
        return Err(format!(
            "model: `{}` is of {}, and img2img is drawn by a model of sdxl",
            model.id,
            crate::loras::store::word(model.family)
        ));
    }
    if !(asked.denoise.is_finite() && (IMG2IMG_DENOISE_MIN..=1.0).contains(&asked.denoise)) {
        return Err(format!(
            "denoise: {} is not from {IMG2IMG_DENOISE_MIN} to 1.0",
            asked.denoise
        ));
    }
    if !(1..=EDIT_COUNT_MAX).contains(&asked.count) {
        return Err(format!(
            "count: {} is not from 1 to {EDIT_COUNT_MAX}",
            asked.count
        ));
    }
    if asked.positive.trim().is_empty() {
        return Err("positive: the prompt is empty".into());
    }
    crate::prompt::checked("positive", &asked.positive)?;
    crate::prompt::checked("negative", &asked.negative)?;
    let round_side = |len: u32| {
        (((len + IMG2IMG_GRID / 2) / IMG2IMG_GRID) * IMG2IMG_GRID).clamp(SIDE_MIN, SIDE_MAX)
    };
    let check_side = |name: &str, given: Option<u32>, fallback: u32| -> Result<u32, String> {
        match given {
            None => Ok(round_side(fallback)),
            Some(side)
                if (SIDE_MIN..=SIDE_MAX).contains(&side) && side.is_multiple_of(IMG2IMG_GRID) =>
            {
                Ok(side)
            }
            Some(side) => Err(format!(
                "{name}: {side} is not a multiple of {IMG2IMG_GRID} from {SIDE_MIN} to {SIDE_MAX}"
            )),
        }
    };
    let width = check_side("width", asked.width, source_size.0)?;
    let height = check_side("height", asked.height, source_size.1)?;
    let steps = match asked.steps {
        None => model.recommended.steps,
        Some(s) if (1..=150).contains(&s) => s,
        Some(s) => return Err(format!("steps: {s} is not from 1 to 150")),
    };
    let cfg = match asked.cfg {
        None => model.recommended.cfg,
        Some(c) if c.is_finite() && (1.0..=30.0).contains(&c) => c,
        Some(c) => return Err(format!("cfg: {c} is not from 1.0 to 30.0")),
    };
    let sampler = match asked.sampler {
        None => model.recommended.sampler.clone(),
        Some(s) if !s.trim().is_empty() => s.trim().to_owned(),
        Some(_) => return Err("sampler: it is empty".into()),
    };
    let scheduler = match asked.scheduler {
        None => model.recommended.scheduler.clone(),
        Some(s) if !s.trim().is_empty() => s.trim().to_owned(),
        Some(_) => return Err("scheduler: it is empty".into()),
    };
    let seeds = seeds(asked.count, asked.seed, random)?;
    validate_controlnets(catalog, model.family, &asked.controlnets)?;
    let (sent, loras) = rendered(&asked.positive, &asked.negative, model.family, render)?;
    let recipe = Recipe {
        model: model.id.clone(),
        family: Some(model.family),
        positive: asked.positive,
        negative: asked.negative,
        sent,
        loras,
        settings: Settings {
            width,
            height,
            steps,
            cfg,
            sampler,
            scheduler,
        },
        gacha: None,
        inputs: vec![asked.picture],
        strength: Some(asked.denoise),
        masked: Some(false),
        tool: None,
        tool_options: ToolOptions::default(),
        edit_options: EditOptions::default(),
        controlnets: asked.controlnets,
    };
    Ok((recipe, seeds))
}

/// The seeds of `count` pictures: `asked` and those that follow it, or from one `random`
/// chooses.
fn seeds(count: u32, asked: Option<u64>, random: u64) -> Result<Vec<u64>, String> {
    // the last seed is the first and the others that follow it
    let others = u64::from(count.max(1) - 1);
    let first = match asked {
        Some(seed) if seed <= SEED_MAX - others => seed,
        Some(seed) => {
            return Err(format!(
                "seed: {seed} and the {others} that follow it are not all at most {SEED_MAX}"
            ));
        }
        None => random % (SEED_MAX - others + 1),
    };
    Ok((first..=first + others).collect())
}

/// The prompts `positive` and `negative` as `render` writes them for `family`, and the LoRAs
/// they name, each once, at the strength it was first named with.
fn rendered(
    positive: &str,
    negative: &str,
    family: Family,
    render: &dyn Fn(&str, Family) -> Result<Rendered, String>,
) -> Result<(Prompts, Vec<Used>), String> {
    let positive = render(positive, family)?;
    let negative = render(negative, family)?;
    // a LoRA is the model's: those either prompt names, the first named of each
    let mut loras: Vec<Used> = Vec::new();
    for used in positive.loras.into_iter().chain(negative.loras) {
        if !loras.iter().any(|known| known.name == used.name) {
            loras.push(used);
        }
    }
    let sent = Prompts {
        positive: positive.text,
        negative: negative.text,
    };
    if sent.positive.trim().is_empty() {
        return Err("positive: the prompt holds no item".into());
    }
    Ok((sent, loras))
}

/// The recipe of the edit `asked` and the seeds of its pictures, by `catalog`; `first` is the
/// size of its first input, `random` chooses the first seed when it is not told, and `render`
/// writes the prompt as the family of the model is sent it.
///
/// # Errors
///
/// Tells what of `asked` cannot be made, or why the prompt could not be written.
pub fn edit(
    catalog: &Catalog,
    asked: EditAsked,
    random: u64,
    render: &dyn Fn(&str, Family) -> Result<Rendered, String>,
    first: Option<(u32, u32)>,
) -> Result<(Recipe, Vec<u64>), String> {
    let model = catalog
        .model(&asked.model)
        .ok_or_else(|| format!("model: there is no model `{}` in the catalogs", asked.model))?;
    let family = model.family;
    if !family.edits() {
        return Err(format!(
            "model: `{}` draws gachas from the prompts alone and takes no pictures: ask for a \
             gacha (/api/gachas)",
            model.id
        ));
    }
    let most = most_pictures(family);
    if asked.inputs.len() > most {
        return Err(format!(
            "inputs: a model of {} takes {most} pictures at most, not {}",
            crate::loras::store::word(family),
            asked.inputs.len()
        ));
    }
    if let Some(twice) = asked
        .inputs
        .iter()
        .enumerate()
        .find_map(|(at, id)| asked.inputs[..at].contains(id).then_some(id))
    {
        return Err(format!("inputs: picture {twice} is given twice"));
    }
    if asked.prompt.trim().is_empty() {
        return Err("prompt: the instruction is empty".into());
    }
    crate::prompt::checked("prompt", &asked.prompt)?;
    if !(1..=EDIT_COUNT_MAX).contains(&asked.count) {
        return Err(format!(
            "count: {} is not from 1 to {EDIT_COUNT_MAX}",
            asked.count
        ));
    }
    let wanted = match (asked.width, asked.height) {
        (Some(width), Some(height)) => Some((width, height)),
        (None, None) => None,
        _ => return Err("width: the width and the height are asked for together".into()),
    };
    let recommended = &model.recommended;
    let (width, height) = size(
        family,
        first,
        wanted,
        (recommended.width, recommended.height),
    )?;
    let seeds = seeds(asked.count, asked.seed, random)?;
    let (sent, loras) = rendered(&asked.prompt, "", family, render)
        .map_err(|error| error.replacen("positive:", "prompt:", 1))?;
    let recipe = Recipe {
        model: model.id.clone(),
        family: Some(family),
        positive: asked.prompt,
        negative: String::new(),
        sent,
        loras,
        settings: Settings {
            width,
            height,
            ..recommended.clone()
        },
        gacha: None,
        inputs: asked.inputs,
        strength: None,
        masked: None,
        tool: None,
        tool_options: ToolOptions::default(),
        edit_options: EditOptions::normalized(family, asked.magic_prompt, asked.snapback),
        controlnets: Vec::new(),
    };
    Ok((recipe, seeds))
}

/// The word an operation is told by.
#[must_use]
pub fn operation_word(operation: Operation) -> &'static str {
    match operation {
        Operation::Upscale => "upscale",
        Operation::Cutout => "cutout",
        Operation::PoseExtract => "pose_extract",
        Operation::Turnaround => "turnaround",
        Operation::Vggt => "vggt",
        Operation::Mesh3d => "mesh_3d",
        Operation::Rig3d => "rig_3d",
    }
}

/// How much larger each side of its picture a tool that does `operation` makes it.
#[must_use]
pub const fn scale(operation: Operation) -> u32 {
    match operation {
        Operation::Upscale => 2,
        Operation::Cutout
        | Operation::PoseExtract
        | Operation::Turnaround
        | Operation::Vggt
        | Operation::Mesh3d
        | Operation::Rig3d => 1,
    }
}

/// The recipe of the work `asked` of a tool that does `operation`, of a picture of `size`, by
/// `catalog`: of the tool asked for, or of the first that does it whose files `has` says
/// `ComfyUI` has (the first of all when none). Its picture is to be one the shelf holds.
///
/// # Errors
///
/// Tells what of `asked` cannot be done.
pub fn work(
    catalog: &Catalog,
    operation: Operation,
    asked: &ToolAsked,
    size: (u32, u32),
    has: impl Fn(&str) -> bool,
) -> Result<Recipe, String> {
    let word = operation_word(operation);
    let tool: &Tool = if let Some(id) = &asked.tool {
        let tool = catalog
            .tool(id)
            .ok_or_else(|| format!("tool: there is no tool `{id}` in the catalogs"))?;
        if tool.kind.operation() != operation {
            return Err(format!(
                "tool: `{id}` does the {}, not the {word}",
                operation_word(tool.kind.operation())
            ));
        }
        tool
    } else {
        let mut doing = catalog
            .tools
            .iter()
            .filter(|tool| tool.kind.operation() == operation);
        let first = doing.clone().next().ok_or_else(|| {
            format!("tool: there is no tool in the catalogs that does the {word}")
        })?;
        doing
            .find(|tool| tool.missing(&has).is_empty())
            .unwrap_or(first)
    };
    let tool_options = validate_tool_options(operation, asked)?;
    let by = tool_options.scale.unwrap_or_else(|| scale(operation));
    let made = (size.0.saturating_mul(by), size.1.saturating_mul(by));
    let (most_side, most_pixels) = (crate::picture::MOST_SIDE, crate::picture::MOST_PIXELS);
    if made.0 > most_side
        || made.1 > most_side
        || u64::from(made.0) * u64::from(made.1) > most_pixels
    {
        return Err(format!(
            "picture: it is {}x{}, which the {word} makes {}x{}, larger than a picture of the \
             shelf: {most_side} a side and {most_pixels} pixels at most",
            size.0, size.1, made.0, made.1
        ));
    }
    Ok(Recipe {
        model: tool.id.clone(),
        family: None,
        positive: String::new(),
        negative: String::new(),
        sent: Prompts {
            positive: String::new(),
            negative: String::new(),
        },
        loras: Vec::new(),
        settings: Settings {
            width: made.0,
            height: made.1,
            steps: 0,
            cfg: 0.0,
            sampler: String::new(),
            scheduler: String::new(),
        },
        gacha: None,
        inputs: vec![asked.picture],
        strength: None,
        masked: None,
        tool: Some(operation),
        tool_options,
        edit_options: EditOptions::default(),
        controlnets: Vec::new(),
    })
}

fn validate_tool_options(operation: Operation, asked: &ToolAsked) -> Result<ToolOptions, String> {
    match operation {
        Operation::Cutout => {
            if asked.scale.is_some() {
                return Err("scale: only upscale takes a scale factor".into());
            }
            if asked.creativity.is_some() {
                return Err("creativity: only upscale takes creativity".into());
            }
            let background = match asked.background {
                None | Some(CutoutBackground::Transparent) => None,
                other => other,
            };
            Ok(ToolOptions {
                background,
                scale: None,
                creativity: None,
            })
        }
        Operation::Upscale => {
            if asked.background.is_some() {
                return Err("background: only cutout takes a background".into());
            }
            let scale = match asked.scale {
                None | Some(2) => None,
                Some(4) => Some(4),
                Some(other) => return Err(format!("scale: {other} is not 2 or 4")),
            };
            let creativity = match asked.creativity {
                None | Some(4) => None,
                Some(c) if c <= 8 => Some(c),
                Some(other) => return Err(format!("creativity: {other} is not from 0 to 8")),
            };
            Ok(ToolOptions {
                background: None,
                scale,
                creativity,
            })
        }
        _ => Ok(ToolOptions::default()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUM: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn catalog() -> Catalog {
        image_desk_catalog::parse(&format!(
            "\
files:
  diffusion_models/one.safetensors: {{url: https://example.com/one, sha256: {SUM}, size: 1, role: model}}
  text_encoders/te.safetensors: {{url: https://example.com/te, sha256: {SUM}, size: 1, role: text_encoder}}
  vae/vae.safetensors: {{url: https://example.com/vae, sha256: {SUM}, size: 1, role: vae}}
  checkpoints/xl.safetensors: {{url: https://example.com/xl, sha256: {SUM}, size: 1, role: model}}
  diffusion_models/sr.safetensors: {{url: https://example.com/sr, sha256: {SUM}, size: 1, role: model}}
  diffusion_models/sr-b.safetensors: {{url: https://example.com/sr-b, sha256: {SUM}, size: 1, role: model}}
  ben3/ben3.pth: {{url: https://example.com/ben3, sha256: {SUM}, size: 1, role: model}}
tools:
  - id: sr
    kind: kandinsky-imagesr
    name: SR
    files: [{{path: diffusion_models/sr.safetensors}}, {{path: vae/vae.safetensors}}]
  - id: sr-b
    kind: kandinsky-imagesr
    name: SR B
    files: [{{path: diffusion_models/sr-b.safetensors}}, {{path: vae/vae.safetensors}}]
  - id: ben3
    kind: ben3
    name: BEN3
    files: [{{path: ben3/ben3.pth}}]
models:
  - id: xl
    family: sdxl
    name: XL
    files: [{{path: checkpoints/xl.safetensors}}]
    recommended: {{width: 1024, height: 1024, steps: 28, cfg: 6, sampler: euler_ancestral, scheduler: normal}}
    gacha: {{cut: 0.3}}
  - id: one
    family: anima
    name: One
    files:
      - path: diffusion_models/one.safetensors
      - path: text_encoders/te.safetensors
      - path: vae/vae.safetensors
    recommended: {{width: 1024, height: 1344, steps: 10, cfg: 1, sampler: euler, scheduler: simple}}
    gacha: {{cut: 0.4}}
  - id: editor
    family: p-h3-image
    name: Editor
    files:
      - path: diffusion_models/one.safetensors
      - path: text_encoders/te.safetensors
      - path: vae/vae.safetensors
    sigmas: [1.0, 0.5, 0]
    recommended: {{width: 2048, height: 2048, steps: 2, cfg: 1, sampler: euler, scheduler: simple}}
  - id: qwen
    family: qwen-image-2.1
    name: Qwen
    files:
      - path: diffusion_models/one.safetensors
      - path: text_encoders/te.safetensors
      - path: vae/vae.safetensors
    recommended: {{width: 1024, height: 1024, steps: 8, cfg: 1, sampler: euler, scheduler: simple}}
  - id: ideogram
    family: ideogram-4.6
    name: Ideogram 4.6
    files:
      - path: diffusion_models/one.safetensors
      - path: text_encoders/te.safetensors
      - path: vae/vae.safetensors
    recommended: {{width: 1024, height: 1024, steps: 12, cfg: 1, sampler: euler, scheduler: simple}}
"
        ))
        .unwrap()
    }

    fn edit_asked(model: &str, inputs: &[i64]) -> EditAsked {
        EditAsked {
            model: model.into(),
            inputs: inputs.to_vec(),
            prompt: "make <Picture 1> a night scene".into(),
            width: None,
            height: None,
            count: 2,
            seed: Some(40),
            magic_prompt: None,
            snapback: None,
        }
    }

    #[test]
    fn an_edit_makes_finished_pictures_of_its_inputs_by_an_edit_model() {
        let first = Some((1024, 1344));
        let (recipe, seeds) = edit(
            &catalog(),
            edit_asked("editor", &[7, 3]),
            0,
            &plain(),
            first,
        )
        .unwrap();
        assert_eq!(seeds, [40, 41]);
        assert_eq!(
            (recipe.family, &recipe.inputs, recipe.gacha),
            (Some(Family::PH3Image), &vec![7, 3], None)
        );
        assert_eq!(recipe.positive, "make <Picture 1> a night scene");
        assert_eq!(
            (recipe.settings.width, recipe.settings.height),
            (1024, 1344),
            "as it is"
        );
        assert_eq!((recipe.settings.steps, recipe.settings.cfg), (2, 1.0));
        // none: made from the words alone, at the size recommended
        let (recipe, _) = edit(&catalog(), edit_asked("editor", &[]), 0, &plain(), None).unwrap();
        assert_eq!(
            (recipe.settings.width, recipe.settings.height),
            (2048, 2048)
        );
    }

    #[test]
    fn an_edit_is_refused_for_what_cannot_be_made() {
        let refused =
            |asked: EditAsked, first| edit(&catalog(), asked, 0, &plain(), first).unwrap_err();
        let first = Some((1024, 1024));
        assert!(refused(edit_asked("one", &[1]), first).contains("gachas"));
        assert!(refused(edit_asked("gone", &[1]), first).contains("model"));
        let nine: Vec<i64> = (1..=9).collect();
        let error = refused(edit_asked("editor", &nine), first);
        assert!(error.contains("inputs") && error.contains('8'), "{error}");
        assert!(edit(&catalog(), edit_asked("qwen", &nine), 0, &plain(), first).is_ok());
        let error = refused(
            EditAsked {
                count: 0,
                ..edit_asked("editor", &[1])
            },
            first,
        );
        assert!(error.contains("count"), "{error}");
        let error = refused(
            EditAsked {
                count: EDIT_COUNT_MAX + 1,
                ..edit_asked("editor", &[1])
            },
            first,
        );
        assert!(error.contains("count"), "{error}");
        let error = refused(
            EditAsked {
                prompt: " ".into(),
                ..edit_asked("editor", &[1])
            },
            first,
        );
        assert!(error.contains("prompt"), "{error}");
        let error = refused(edit_asked("editor", &[1, 1]), first);
        assert!(error.contains("twice"), "{error}");
        let error = refused(
            EditAsked {
                width: Some(4096),
                height: Some(4096),
                ..edit_asked("editor", &[])
            },
            None,
        );
        assert!(error.contains("width"), "{error}");
    }

    fn tool_asked(tool: Option<&str>) -> ToolAsked {
        ToolAsked {
            picture: 7,
            tool: tool.map(str::to_owned),
            ..ToolAsked::default()
        }
    }

    #[test]
    fn a_tool_makes_one_picture_of_one_of_the_shelf_and_says_what_it_did() {
        let all = |_: &str| true;
        let recipe = work(
            &catalog(),
            Operation::Upscale,
            &tool_asked(None),
            (832, 1216),
            all,
        )
        .unwrap();
        assert_eq!(
            (recipe.model.as_str(), recipe.tool, recipe.family),
            ("sr", Some(Operation::Upscale), None),
            "the first tool that upscales"
        );
        assert_eq!(recipe.inputs, [7]);
        assert_eq!(
            (recipe.settings.width, recipe.settings.height),
            (1664, 2432),
            "twice as large"
        );
        assert_eq!((recipe.positive.as_str(), recipe.gacha), ("", None));
        assert!(recipe.loras.is_empty());
        let recipe = work(
            &catalog(),
            Operation::Cutout,
            &tool_asked(None),
            (832, 1216),
            all,
        )
        .unwrap();
        assert_eq!(
            (recipe.model.as_str(), recipe.tool),
            ("ben3", Some(Operation::Cutout))
        );
        assert_eq!(
            (recipe.settings.width, recipe.settings.height),
            (832, 1216),
            "of its size"
        );
        // the one asked for, or the first whose files ComfyUI has
        let asked = work(
            &catalog(),
            Operation::Upscale,
            &tool_asked(Some("sr-b")),
            (64, 64),
            all,
        )
        .unwrap();
        assert_eq!(asked.model, "sr-b");
        let had = work(
            &catalog(),
            Operation::Upscale,
            &tool_asked(None),
            (64, 64),
            |path: &str| path != "diffusion_models/sr.safetensors",
        )
        .unwrap();
        assert_eq!(had.model, "sr-b");
    }

    #[test]
    fn a_tool_is_refused_for_what_it_cannot_do() {
        let refused = |operation, asked: ToolAsked, size| {
            work(&catalog(), operation, &asked, size, |_: &str| true).unwrap_err()
        };
        let error = refused(Operation::Upscale, tool_asked(Some("gone")), (64, 64));
        assert!(error.contains("tool") && error.contains("gone"), "{error}");
        let error = refused(Operation::Upscale, tool_asked(Some("ben3")), (64, 64));
        assert!(
            error.contains("ben3") && error.contains("upscale"),
            "{error}"
        );
        let error = refused(Operation::Upscale, tool_asked(Some("xl")), (64, 64));
        assert!(error.contains("xl"), "a model is no tool: {error}");
        let none = image_desk_catalog::parse("").unwrap();
        let error = work(
            &none,
            Operation::Cutout,
            &tool_asked(None),
            (64, 64),
            |_: &str| true,
        )
        .unwrap_err();
        assert!(
            error.contains("no tool") && error.contains("cutout"),
            "{error}"
        );
        // twice as large is to be a picture the shelf holds: 8192 a side, 40 megapixels
        for size in [(4097, 100), (100, 4097), (4096, 2500)] {
            let error = refused(Operation::Upscale, tool_asked(None), size);
            assert!(
                error.contains("picture") && error.contains("8192"),
                "{error}"
            );
        }
        assert!(
            work(
                &catalog(),
                Operation::Upscale,
                &tool_asked(None),
                (4096, 2048),
                |_: &str| true
            )
            .is_ok()
        );
        assert!(
            work(
                &catalog(),
                Operation::Cutout,
                &tool_asked(None),
                (8192, 4096),
                |_: &str| true
            )
            .is_ok(),
            "a cutout keeps its size"
        );
    }

    fn inpaint_asked(model: &str) -> InpaintAsked {
        InpaintAsked {
            picture: 7,
            mask: String::new(),
            model: model.into(),
            positive: "a smile".into(),
            negative: "blurry".into(),
            strength: None,
            count: 2,
            seed: Some(3),
        }
    }

    #[test]
    fn an_inpaint_draws_its_picture_again_where_its_mask_paints_with_a_model_of_sdxl() {
        let (recipe, seeds) =
            inpaint(&catalog(), inpaint_asked("xl"), 0, &plain(), (832, 1216)).unwrap();
        assert_eq!(seeds, [3, 4]);
        assert_eq!(
            (recipe.family, &recipe.inputs, recipe.gacha, recipe.strength),
            (Some(Family::Sdxl), &vec![7], None, Some(INPAINT_STRENGTH))
        );
        assert_eq!(
            (recipe.settings.width, recipe.settings.height),
            (832, 1216),
            "the picture's"
        );
        assert_eq!((recipe.settings.steps, recipe.settings.cfg), (28, 6.0));
        assert_eq!(
            (recipe.sent.positive.as_str(), recipe.sent.negative.as_str()),
            ("a smile", "blurry")
        );
        let asked = InpaintAsked {
            strength: Some(0.4),
            ..inpaint_asked("xl")
        };
        assert_eq!(
            inpaint(&catalog(), asked, 0, &plain(), (64, 64))
                .unwrap()
                .0
                .strength,
            Some(0.4)
        );
    }

    #[test]
    fn an_inpaint_is_refused_for_what_cannot_be_drawn() {
        let refused =
            |asked: InpaintAsked| inpaint(&catalog(), asked, 0, &plain(), (64, 64)).unwrap_err();
        assert!(refused(inpaint_asked("one")).contains("sdxl"));
        assert!(refused(inpaint_asked("editor")).contains("sdxl"));
        for strength in [0.0, 1.5, f64::NAN] {
            let error = refused(InpaintAsked {
                strength: Some(strength),
                ..inpaint_asked("xl")
            });
            assert!(error.contains("strength"), "{strength}: {error}");
        }
        let error = refused(InpaintAsked {
            count: 0,
            ..inpaint_asked("xl")
        });
        assert!(error.contains("count"), "{error}");
        let error = refused(InpaintAsked {
            positive: " ".into(),
            ..inpaint_asked("xl")
        });
        assert!(error.contains("positive"), "{error}");
    }

    #[test]
    fn a_gacha_of_a_model_that_edits_is_refused() {
        let asked = Asked {
            model: "editor".into(),
            ..asked()
        };
        let error = gacha(&catalog(), asked, 0, &plain()).unwrap_err();
        assert!(error.contains("edits"), "{error}");
    }

    #[test]
    fn an_edit_keeps_the_shape_of_its_first_picture_within_the_largest_its_family_makes() {
        use Family::{MinimaxH3Image, PH3Image, QwenImage21};
        let recommended = (2048, 2048);
        // as it is, on the grid
        assert_eq!(
            size(PH3Image, Some((1024, 1344)), None, recommended),
            Ok((1024, 1344))
        );
        assert_eq!(
            size(PH3Image, Some((1000, 1500)), None, recommended),
            Ok((992, 1504))
        );
        // brought within the largest
        assert_eq!(
            size(QwenImage21, Some((4096, 4096)), None, recommended),
            Ok((2048, 2048))
        );
        assert_eq!(
            size(QwenImage21, Some((4000, 2000)), None, recommended),
            Ok((2912, 1440))
        );
        assert_eq!(
            size(PH3Image, Some((6000, 4000)), None, recommended),
            Ok((3552, 2368))
        );
        assert_eq!(
            size(MinimaxH3Image, Some((6000, 4000)), None, recommended),
            Ok((4992, 3328))
        );
        // an asked size is the area, of the shape of the first picture
        assert_eq!(
            size(PH3Image, Some((1000, 500)), Some((1024, 1024)), recommended),
            Ok((1440, 736))
        );
        // words alone: the size asked, or that recommended
        assert_eq!(
            size(PH3Image, None, Some((1536, 1024)), recommended),
            Ok((1536, 1024))
        );
        assert_eq!(size(PH3Image, None, None, recommended), Ok((2048, 2048)));
        assert!(size(QwenImage21, None, Some((4096, 2048)), recommended).is_err());
        assert!(
            size(PH3Image, None, Some((1000, 1024)), recommended).is_err(),
            "off the grid"
        );
        assert!(
            size(PH3Image, None, Some((128, 1024)), recommended).is_err(),
            "too small"
        );
        // Ideogram 4.6 floors reference dimensions to 32px grid for Snapback and enforces 6:1 & 4096
        assert_eq!(
            size(Family::Ideogram46, Some((1000, 1500)), None, recommended),
            Ok((992, 1472))
        );
        assert_eq!(
            size(Family::Ideogram46, Some((1024, 1344)), None, recommended),
            Ok((1024, 1344))
        );
        assert_eq!(
            size(Family::Ideogram46, Some((6000, 3000)), None, recommended),
            Ok((4096, 2048))
        );
        assert!(
            size(Family::Ideogram46, None, Some((2048, 256)), recommended).is_err(),
            "exceeds 6:1 aspect ratio"
        );
        assert_eq!(
            size(Family::Ideogram46, None, Some((1536, 256)), recommended),
            Ok((1536, 256)),
            "exactly 6:1 is allowed"
        );
    }

    #[test]
    fn ideogram_46_edit_options_record_non_default_switches_and_ignore_on_other_families() {
        let (recipe, _) = edit(
            &catalog(),
            EditAsked {
                magic_prompt: Some(false),
                snapback: Some(false),
                ..edit_asked("ideogram", &[1])
            },
            0,
            &plain(),
            Some((1024, 1024)),
        )
        .unwrap();
        assert_eq!(
            recipe.edit_options,
            EditOptions {
                magic_prompt: Some(false),
                snapback: Some(false),
            }
        );
        let (default_recipe, _) = edit(
            &catalog(),
            EditAsked {
                magic_prompt: Some(true),
                snapback: Some(true),
                ..edit_asked("ideogram", &[1])
            },
            0,
            &plain(),
            Some((1024, 1024)),
        )
        .unwrap();
        assert!(default_recipe.edit_options.is_empty());
        // Non-Ideogram families drop Ideogram-only edit options so `/api/edits/many` stays clean
        let (other_recipe, _) = edit(
            &catalog(),
            EditAsked {
                magic_prompt: Some(false),
                snapback: Some(false),
                ..edit_asked("qwen", &[1])
            },
            0,
            &plain(),
            Some((1024, 1024)),
        )
        .unwrap();
        assert!(other_recipe.edit_options.is_empty());
    }

    #[test]
    fn a_model_takes_as_many_pictures_as_its_family_does() {
        use Family::{
            Anima, Ideogram46, Krea2, MinimaxH3Image, MossImage, PH3Image, QwenImage21, Sdxl,
        };
        let most: Vec<usize> = [
            Sdxl,
            Anima,
            Krea2,
            MossImage,
            MinimaxH3Image,
            PH3Image,
            QwenImage21,
            Ideogram46,
        ]
        .into_iter()
        .map(most_pictures)
        .collect();
        assert_eq!(most, [0, 0, 0, 0, 16, 8, 10, 10]);
    }

    /// Writes a prompt as it is.
    fn plain() -> impl Fn(&str, Family) -> Result<Rendered, String> {
        |text, _| {
            Ok(Rendered {
                text: text.to_owned(),
                loras: Vec::new(),
            })
        }
    }

    fn asked() -> Asked {
        Asked {
            model: "one".into(),
            positive: "a lighthouse on a cliff".into(),
            negative: String::new(),
            width: None,
            height: None,
            count: 3,
            seed: Some(1000),
            controlnets: Vec::new(),
            pose_id: None,
            apply_pose_tags: true,
            steps: None,
            cfg: None,
        }
    }

    #[test]
    fn a_prompt_longer_than_its_bound_is_refused_by_its_name() {
        let long = "a, ".repeat(crate::prompt::MOST);
        let error = gacha(
            &catalog(),
            Asked {
                positive: long.clone(),
                ..asked()
            },
            0,
            &plain(),
        )
        .unwrap_err();
        assert!(error.starts_with("positive:"), "{error}");
        let error = gacha(
            &catalog(),
            Asked {
                negative: long.clone(),
                ..asked()
            },
            0,
            &plain(),
        )
        .unwrap_err();
        assert!(error.starts_with("negative:"), "{error}");
        let error = inpaint(
            &catalog(),
            InpaintAsked {
                negative: long.clone(),
                ..inpaint_asked("xl")
            },
            0,
            &plain(),
            (64, 64),
        )
        .unwrap_err();
        assert!(error.starts_with("negative:"), "{error}");
        let error = edit(
            &catalog(),
            EditAsked {
                prompt: long,
                ..edit_asked("editor", &[])
            },
            0,
            &plain(),
            None,
        )
        .unwrap_err();
        assert!(error.starts_with("prompt:"), "{error}");
    }

    #[test]
    fn a_gacha_takes_the_settings_the_catalog_recommends_for_its_model_now() {
        let (recipe, _) = gacha(&catalog(), asked(), 0, &plain()).unwrap();
        assert_eq!(
            recipe,
            Recipe {
                model: "one".into(),
                family: Some(Family::Anima),
                positive: "a lighthouse on a cliff".into(),
                negative: String::new(),
                sent: Prompts {
                    positive: "a lighthouse on a cliff".into(),
                    negative: String::new(),
                },
                loras: Vec::new(),
                settings: Settings {
                    width: 1024,
                    height: 1344,
                    steps: 10,
                    cfg: 1.0,
                    sampler: "euler".into(),
                    scheduler: "simple".into(),
                },
                gacha: Some(Gacha { cut: 0.4 }),
                inputs: Vec::new(),
                strength: None,
                masked: None,
                tool: None,
                tool_options: ToolOptions::default(),
                edit_options: EditOptions::default(),
                controlnets: Vec::new(),
            }
        );
    }

    #[test]
    fn the_prompts_are_kept_as_written_and_as_the_family_of_the_model_is_sent_them() {
        let render = |text: &str, family: Family| {
            Ok(Rendered {
                text: format!("{family:?}: {}", text.to_uppercase()),
                loras: Vec::new(),
            })
        };
        let asked = Asked {
            negative: "blurry".into(),
            ..asked()
        };
        let (recipe, _) = gacha(&catalog(), asked, 0, &render).unwrap();
        assert_eq!(recipe.positive, "a lighthouse on a cliff");
        assert_eq!(
            recipe.sent,
            Prompts {
                positive: "Anima: A LIGHTHOUSE ON A CLIFF".into(),
                negative: "Anima: BLURRY".into(),
            }
        );
        let separators = Asked {
            positive: " , \n ,".into(),
            ..self::asked()
        };
        let render = |text: &str, _: Family| {
            Ok(Rendered {
                text: text.replace([',', '\n'], "").trim().to_owned(),
                loras: Vec::new(),
            })
        };
        let error = gacha(&catalog(), separators, 0, &render).unwrap_err();
        assert!(
            error.contains("positive"),
            "nothing is left to send: {error}"
        );
        let refuse = |_: &str, _: Family| Err("the dictionary failed".to_owned());
        assert_eq!(
            gacha(&catalog(), self::asked(), 0, &refuse).unwrap_err(),
            "the dictionary failed"
        );
    }

    #[test]
    fn a_gacha_lacks_the_files_of_its_model_and_its_loras_that_comfyui_has_not() {
        let catalog = catalog();
        let model = catalog.model("one").unwrap();
        let (mut recipe, _) = gacha(&catalog, asked(), 0, &plain()).unwrap();
        recipe.loras = vec![Used {
            name: "sea".into(),
            file: "loras/image-desk/civitai-1.safetensors".into(),
            strength: 1.0,
        }];
        assert_eq!(
            recipe.files(model).collect::<Vec<_>>(),
            [
                "diffusion_models/one.safetensors",
                "text_encoders/te.safetensors",
                "vae/vae.safetensors",
                "loras/image-desk/civitai-1.safetensors",
            ]
        );
        let has = |path: &str| !path.starts_with("loras/") && !path.starts_with("vae/");
        assert_eq!(
            recipe.missing(model, has),
            [
                "vae/vae.safetensors",
                "loras/image-desk/civitai-1.safetensors"
            ]
        );
        assert!(recipe.missing(model, |_| true).is_empty());
    }

    #[test]
    fn the_loras_either_prompt_names_are_drawn_with_each_once() {
        let used = |name: &str, strength: f64| Used {
            name: name.into(),
            file: format!("loras/image-desk/{name}.safetensors"),
            strength,
        };
        let render = |text: &str, _: Family| {
            let loras = match text {
                "a lighthouse on a cliff" => vec![used("sea", 0.8), used("sky", 1.0)],
                _ => vec![used("sky", 0.5), used("rain", 0.3)],
            };
            Ok(Rendered {
                text: text.to_owned(),
                loras,
            })
        };
        let asked = Asked {
            negative: "blurry".into(),
            ..asked()
        };
        let (recipe, _) = gacha(&catalog(), asked, 0, &render).unwrap();
        assert_eq!(
            recipe.loras,
            [used("sea", 0.8), used("sky", 1.0), used("rain", 0.3)]
        );
    }

    #[test]
    fn the_size_asked_for_takes_the_place_of_the_one_recommended() {
        let asked = Asked {
            width: Some(832),
            height: Some(1216),
            negative: "blurry".into(),
            ..asked()
        };
        let (recipe, _) = gacha(&catalog(), asked, 0, &plain()).unwrap();
        assert_eq!((recipe.settings.width, recipe.settings.height), (832, 1216));
        assert_eq!(recipe.negative, "blurry");
    }

    #[test]
    fn the_candidates_have_the_seeds_that_follow_the_one_asked_for() {
        let (_, seeds) = gacha(&catalog(), asked(), 0, &plain()).unwrap();
        assert_eq!(seeds, [1000, 1001, 1002]);
        let last = Asked {
            seed: Some(SEED_MAX - 2),
            ..asked()
        };
        let (_, seeds) = gacha(&catalog(), last, 0, &plain()).unwrap();
        assert_eq!(seeds, [SEED_MAX - 2, SEED_MAX - 1, SEED_MAX]);
    }

    #[test]
    fn without_a_seed_the_desk_chooses_one_whose_followers_all_fit() {
        let unseeded = || Asked {
            seed: None,
            count: 25,
            ..asked()
        };
        let (_, seeds) = gacha(&catalog(), unseeded(), 12_345, &plain()).unwrap();
        assert_eq!(seeds.len(), 25);
        assert!(
            seeds.windows(2).all(|pair| pair[1] == pair[0] + 1),
            "{seeds:?}"
        );
        let (_, other) = gacha(&catalog(), unseeded(), 67_890, &plain()).unwrap();
        assert_ne!(seeds[0], other[0], "another choice, another seed");
        for random in [0, u64::MAX, SEED_MAX, SEED_MAX - 24, SEED_MAX + 1] {
            let (_, seeds) = gacha(&catalog(), unseeded(), random, &plain()).unwrap();
            assert!(seeds[24] <= SEED_MAX, "{random}: {seeds:?}");
        }
    }

    #[test]
    fn what_cannot_be_drawn_is_refused_by_name() {
        for (asked, named) in [
            (
                Asked {
                    model: "two".into(),
                    ..asked()
                },
                "two",
            ),
            (
                Asked {
                    positive: " \n".into(),
                    ..asked()
                },
                "prompt",
            ),
            (
                Asked {
                    count: 0,
                    ..asked()
                },
                "count",
            ),
            (
                Asked {
                    count: COUNT_MAX + 1,
                    ..asked()
                },
                "count",
            ),
            (
                Asked {
                    width: Some(1000),
                    ..asked()
                },
                "width",
            ),
            (
                Asked {
                    height: Some(SIDE_MIN - SIDE_STEP),
                    ..asked()
                },
                "height",
            ),
            (
                Asked {
                    width: Some(SIDE_MAX + SIDE_STEP),
                    ..asked()
                },
                "width",
            ),
            (
                Asked {
                    seed: Some(SEED_MAX - 1),
                    ..asked()
                },
                "seed",
            ),
        ] {
            let error =
                gacha(&catalog(), asked.clone(), 0, &plain()).expect_err(&format!("{asked:?}"));
            assert!(error.contains(named), "{asked:?}: {error}");
        }
        // the sides at the ends of what is allowed
        let edges = Asked {
            width: Some(SIDE_MIN),
            height: Some(SIDE_MAX),
            count: COUNT_MAX,
            ..asked()
        };
        assert!(gacha(&catalog(), edges, 0, &plain()).is_ok());
    }

    #[test]
    fn gacha_steps_and_cfg_overrides_apply_when_valid_and_refuse_out_of_range() {
        let custom = Asked {
            steps: Some(28),
            cfg: Some(5.5),
            ..asked()
        };
        let (recipe, _) = gacha(&catalog(), custom, 0, &plain()).unwrap();
        assert_eq!(recipe.settings.steps, 28);
        assert!((recipe.settings.cfg - 5.5).abs() < 1e-9);

        for bad_steps in [0, 151] {
            let err = gacha(
                &catalog(),
                Asked {
                    steps: Some(bad_steps),
                    ..asked()
                },
                0,
                &plain(),
            )
            .unwrap_err();
            assert!(err.starts_with("steps:"), "{bad_steps}: {err}");
        }
        for bad_cfg in [0.5, 30.5, f64::NAN] {
            let err = gacha(
                &catalog(),
                Asked {
                    cfg: Some(bad_cfg),
                    ..asked()
                },
                0,
                &plain(),
            )
            .unwrap_err();
            assert!(err.starts_with("cfg:"), "{bad_cfg}: {err}");
        }
    }

    #[test]
    fn tool_options_customize_cutout_and_upscale() {
        let all = |_: &str| true;
        let white_cut = work(
            &catalog(),
            Operation::Cutout,
            &ToolAsked {
                background: Some(CutoutBackground::White),
                ..tool_asked(None)
            },
            (512, 512),
            all,
        )
        .unwrap();
        assert_eq!(
            white_cut.tool_options.background,
            Some(CutoutBackground::White)
        );
        let default_cut = work(
            &catalog(),
            Operation::Cutout,
            &ToolAsked {
                background: Some(CutoutBackground::Transparent),
                ..tool_asked(None)
            },
            (512, 512),
            all,
        )
        .unwrap();
        assert!(default_cut.tool_options.is_empty());

        let up4 = work(
            &catalog(),
            Operation::Upscale,
            &ToolAsked {
                scale: Some(4),
                creativity: Some(7),
                ..tool_asked(None)
            },
            (512, 768),
            all,
        )
        .unwrap();
        assert_eq!((up4.settings.width, up4.settings.height), (2048, 3072));
        assert_eq!(up4.tool_options.scale, Some(4));
        assert_eq!(up4.tool_options.creativity, Some(7));
    }

    #[test]
    fn tool_options_refuse_invalid_combinations() {
        let all = |_: &str| true;
        // 4x upscale exceeding 8192 max side is refused
        let too_big = work(
            &catalog(),
            Operation::Upscale,
            &ToolAsked {
                scale: Some(4),
                ..tool_asked(None)
            },
            (2049, 512),
            all,
        )
        .unwrap_err();
        assert!(too_big.contains("8192"), "{too_big}");

        // Invalid cross-operation options and bounds
        let bad_scale = work(
            &catalog(),
            Operation::Upscale,
            &ToolAsked {
                scale: Some(3),
                ..tool_asked(None)
            },
            (512, 512),
            all,
        )
        .unwrap_err();
        assert!(bad_scale.starts_with("scale:"), "{bad_scale}");

        let bad_creativity = work(
            &catalog(),
            Operation::Upscale,
            &ToolAsked {
                creativity: Some(9),
                ..tool_asked(None)
            },
            (512, 512),
            all,
        )
        .unwrap_err();
        assert!(
            bad_creativity.starts_with("creativity:"),
            "{bad_creativity}"
        );

        let bg_on_upscale = work(
            &catalog(),
            Operation::Upscale,
            &ToolAsked {
                background: Some(CutoutBackground::Black),
                ..tool_asked(None)
            },
            (512, 512),
            all,
        )
        .unwrap_err();
        assert!(bg_on_upscale.starts_with("background:"), "{bg_on_upscale}");

        let scale_on_cutout = work(
            &catalog(),
            Operation::Cutout,
            &ToolAsked {
                scale: Some(4),
                ..tool_asked(None)
            },
            (512, 512),
            all,
        )
        .unwrap_err();
        assert!(scale_on_cutout.starts_with("scale:"), "{scale_on_cutout}");
    }
}
