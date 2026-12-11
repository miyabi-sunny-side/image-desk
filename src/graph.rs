//! The graph `ComfyUI` draws a picture with, in the form of its API (`POST /prompt`). The
//! families of models differ in how they are loaded and in their empty latent; the sampling
//! is the same for all of them, so that a draft and the finished picture of one seed are the
//! same picture at two points of one schedule.
use image_desk_catalog::{
    Catalog, Family, Gacha, LoraTarget, Model, Role, Settings, Tool, ToolKind,
};
use serde_json::{Map, Value, json};

use crate::orders::EditOptions;
use crate::picture;

/// A `ControlNet` slot applied to positive and negative conditioning.
#[derive(Debug, Clone, PartialEq)]
pub struct ControlInput {
    pub file: String,
    pub union_type: Option<&'static str>,
    pub image_name: String,
    pub strength: f64,
    pub start_percent: f64,
    pub end_percent: f64,
}

/// What a picture is drawn from. Its settings are its own: those the catalog recommended when
/// it was asked for, which the catalog may since have changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Order<'a> {
    pub positive: &'a str,
    pub negative: &'a str,
    pub seed: u64,
    /// The size, the steps, the guidance and the sampling of the finished picture.
    pub settings: &'a Settings,
    /// How much of the schedule of the finished picture a draft runs: an edit draws none.
    pub gacha: Option<Gacha>,
    /// The user's LoRAs, each by its name as `ComfyUI` lists it and its strength, applied after
    /// those of the catalog.
    pub loras: &'a [(String, f64)],
    /// `ControlNet` guidance slots chained onto positive and negative conditioning.
    pub controlnets: &'a [ControlInput],
    /// Optional family-specific edit switches (Ideogram 4.6 Magic Prompt / Snapback).
    pub edit_options: EditOptions,
}

/// Which picture of an order is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    /// A quick draft, to choose among many.
    Gacha,
    /// The finished picture: the whole schedule, decoded by the model's own VAE.
    Final,
}

/// The node of the graph whose images are the picture.
pub const PICTURE: &str = "picture";

/// The graph that draws `order` with `model` of `catalog`. `listed` names a file of the
/// catalog, by its path inside `models/`, as `ComfyUI` lists it, or tells that it is not there.
///
/// # Errors
///
/// Tells which file the model cannot be drawn without is not there, or which of its files
/// its family cannot load.
pub fn graph(
    catalog: &Catalog,
    model: &Model,
    order: &Order,
    pass: Pass,
    listed: &dyn Fn(&str) -> Option<String>,
) -> Result<Value, String> {
    if model.family.edits() {
        return Err(format!(
            "`{}` edits pictures: it is drawn by an edit, not a gacha",
            model.id
        ));
    }
    let files = Files::of(catalog, model, listed)?;
    let way = Way::of(model.family);
    let mut nodes = Nodes::default();

    let (weights, text_encoder, vae) = files.load(&way, &mut nodes)?;
    let (weights, text_encoder) = user_loras(&mut nodes, &way, order.loras, weights, text_encoder);
    let settings = order.settings;
    encode(&mut nodes, order, settings.cfg, &text_encoder);
    let (positive, negative) = apply_controlnets(
        &mut nodes,
        order.controlnets,
        link("positive", 0),
        link("negative", 0),
        &vae,
    );
    nodes.add(
        "latent",
        way.empty_latent,
        json!({"width": settings.width, "height": settings.height, "batch_size": 1}),
    );
    nodes.add("noise", "RandomNoise", json!({"noise_seed": order.seed}));
    nodes.add(
        "guider",
        "CFGGuider",
        json!({
            "model": weights,
            "positive": positive,
            "negative": negative,
            "cfg": settings.cfg,
        }),
    );
    nodes.add(
        "sampler",
        "KSamplerSelect",
        json!({"sampler_name": settings.sampler}),
    );
    nodes.add(
        "sigmas",
        "BasicScheduler",
        json!({"model": weights, "scheduler": settings.scheduler, "steps": settings.steps, "denoise": 1.0}),
    );
    // a draft runs the first part of the very schedule of the finished picture, and is the
    // estimate of the finished picture there: the same picture, not yet detailed
    let (sigmas, sampled) = match pass {
        Pass::Gacha => {
            let cut = order
                .gacha
                .ok_or("a gacha without the share of its drafts")?
                .cut;
            let step = share(cut, settings.steps);
            nodes.add(
                "cut",
                "SplitSigmas",
                json!({"sigmas": link("sigmas", 0), "step": step}),
            );
            (link("cut", 0), 1)
        }
        Pass::Final => (link("sigmas", 0), 0),
    };
    nodes.add(
        "sample",
        "SamplerCustomAdvanced",
        json!({
            "noise": link("noise", 0),
            "guider": link("guider", 0),
            "sampler": link("sampler", 0),
            "sigmas": sigmas,
            "latent_image": link("latent", 0),
        }),
    );
    let decoder = match (pass, &files.tiny) {
        (Pass::Gacha, Some(tiny)) => {
            nodes.add("tiny-vae", "VAELoader", json!({"vae_name": tiny}));
            link("tiny-vae", 0)
        }
        _ => vae,
    };
    nodes.add(
        "decode",
        "VAEDecode",
        json!({"samples": link("sample", sampled), "vae": decoder}),
    );
    let mut picture = link("decode", 0);
    // a draft is shrunk in the graph to the small picture it is kept as, so that what ComfyUI
    // keeps of it and sends is small
    let (width, height) = picture::within(settings.width, settings.height);
    if pass == Pass::Gacha && (width, height) != (settings.width, settings.height) {
        nodes.add(
            "shrink",
            "ImageScale",
            json!({"image": picture, "upscale_method": "area", "width": width, "height": height, "crop": "disabled"}),
        );
        picture = link("shrink", 0);
    }
    // shown, not saved: ComfyUI keeps it among its temporary files, not in its output
    nodes.add(PICTURE, "PreviewImage", json!({"images": picture}));
    Ok(Value::Object(nodes.0))
}

/// Applies the user's `loras` after those of the catalog, to the model `weights` and, where
/// `way` says so, to the `text_encoder`. Answers with where both come out.
fn user_loras(
    nodes: &mut Nodes,
    way: &Way,
    loras: &[(String, f64)],
    mut weights: Value,
    mut text_encoder: Value,
) -> (Value, Value) {
    for (at, (name, strength)) in loras.iter().enumerate() {
        let id = format!("user-lora-{}", at + 1);
        if way.lora_on_text_encoder {
            nodes.add(
                &id,
                "LoraLoader",
                json!({"model": weights, "clip": text_encoder, "lora_name": name,
                       "strength_model": strength, "strength_clip": strength}),
            );
            text_encoder = link(&id, 1);
        } else {
            nodes.add(
                &id,
                "LoraLoaderModelOnly",
                json!({"model": weights, "lora_name": name, "strength_model": strength}),
            );
        }
        weights = link(&id, 0);
    }
    (weights, text_encoder)
}

/// Chains `ControlNet` slots onto `(positive, negative)` conditioning in slot order.
///
/// Multiple slots referencing the same `ControlNet` file share a single `ControlNetLoader` node
/// and only branch `SetUnionControlNetType`, preventing duplicate VRAM/RAM loads.
///
/// Control images are passed directly to `ControlNetApplyAdvanced`; when a control image's
/// dimensions differ from the target latent size, ComfyUI resizes with center-cropping
/// (`common_upscale(..., "center")`) to preserve proportions without stretching.
fn apply_controlnets(
    nodes: &mut Nodes,
    controlnets: &[ControlInput],
    mut positive: Value,
    mut negative: Value,
    vae: &Value,
) -> (Value, Value) {
    let mut loaders: std::collections::HashMap<&str, String> = std::collections::HashMap::new();
    for (idx, cn) in controlnets.iter().enumerate() {
        let i = idx + 1;
        let load_id = loaders
            .entry(cn.file.as_str())
            .or_insert_with(|| {
                let id = format!("cn-load-{i}");
                nodes.add(
                    &id,
                    "ControlNetLoader",
                    json!({"control_net_name": cn.file}),
                );
                id
            })
            .clone();
        let cn_ref = if let Some(union_type) = cn.union_type {
            let type_id = format!("cn-type-{i}");
            nodes.add(
                &type_id,
                "SetUnionControlNetType",
                json!({"control_net": link(&load_id, 0), "type": union_type}),
            );
            link(&type_id, 0)
        } else {
            link(&load_id, 0)
        };
        let img_id = format!("cn-img-{i}");
        nodes.add(&img_id, "LoadImage", json!({"image": cn.image_name}));
        let apply_id = format!("cn-apply-{i}");
        nodes.add(
            &apply_id,
            "ControlNetApplyAdvanced",
            json!({
                "positive": positive,
                "negative": negative,
                "control_net": cn_ref,
                "image": link(&img_id, 0),
                "vae": vae.clone(),
                "strength": cn.strength,
                "start_percent": cn.start_percent,
                "end_percent": cn.end_percent,
            }),
        );
        positive = link(&apply_id, 0);
        negative = link(&apply_id, 1);
    }
    (positive, negative)
}

/// The graph that makes a finished picture of an edit: `order` with `model`, a model that
/// edits pictures, from `pictures`, each by the name `LoadImage` loads it by, the first the one
/// it edits. The size is the order's. Wired as the workflows ComfyUI brings for each family
/// (`image_minimax_h3_image_edit`, `image_p_h3_image_edit`,
/// `image_qwen_image_2_1_turbo_image_edit`), without their prompt upsamplers.
///
/// # Errors
///
/// As [`graph`], and when `model` draws gachas.
pub fn edit(
    catalog: &Catalog,
    model: &Model,
    order: &Order,
    pictures: &[String],
    listed: &dyn Fn(&str) -> Option<String>,
) -> Result<Value, String> {
    if !model.family.edits() {
        return Err(format!(
            "`{}` draws gachas from the prompts alone, and edits no pictures",
            model.id
        ));
    }
    let files = Files::of(catalog, model, listed)?;
    let way = Way::of(model.family);
    let mut nodes = Nodes::default();
    let (weights, text_encoder, vae) = files.load(&way, &mut nodes)?;
    let (weights, text_encoder) = user_loras(&mut nodes, &way, order.loras, weights, text_encoder);
    let mut loaded = Vec::new();
    for (at, name) in pictures.iter().enumerate() {
        let id = format!("picture-{}", at + 1);
        nodes.add(&id, "LoadImage", json!({"image": name}));
        loaded.push(link(&id, 0));
    }
    let taken = Taken {
        weights,
        text_encoder,
        vae: vae.clone(),
        pictures: loaded,
    };
    if model.family == Family::Ideogram46 {
        ideogram46_edit(&mut nodes, order, &taken, files.magic_prompt_lora.as_ref());
        return Ok(Value::Object(nodes.0));
    }
    let conditioned = if model.family == Family::QwenImage21 {
        qwen_condition(&mut nodes, order, taken)
    } else {
        h3_condition(&mut nodes, model.family, order, taken)
    };
    sample(&mut nodes, model, order, &conditioned);
    nodes.add(
        "decode",
        "VAEDecode",
        json!({"samples": link("sample", 0), "vae": vae}),
    );
    let mut picture = link("decode", 0);
    // the VAE of Qwen-Image 2.1 makes a picture with alpha: a finished picture has none
    if model.family == Family::QwenImage21 {
        nodes.add("opaque", "SplitImageWithAlpha", json!({"image": picture}));
        picture = link("opaque", 0);
    }
    nodes.add(PICTURE, "PreviewImage", json!({"images": picture}));
    Ok(Value::Object(nodes.0))
}

/// What an edit model takes: the model, its text encoder and its VAE as they come out of their
/// loaders, and the pictures loaded.
struct Taken {
    weights: Value,
    text_encoder: Value,
    vae: Value,
    pictures: Vec<Value>,
}

/// What an edit model is sampled with: the model as it is sampled, the two conditionings, and
/// the latent it is sampled in.
struct Conditioned {
    weights: Value,
    positive: Value,
    negative: Value,
    latent: Value,
}

/// Encodes the Ideogram 4.6 prompt (optionally via `Ideogram46MagicPrompt` on a CLIP-only LoRA,
/// then always via `CLIPTextEncode` on the untouched base CLIP) and chains any reference images
/// through 32px-aligned `ResizeImageMaskNode` -> `VAEEncode` -> `ReferenceLatent`.
fn ideogram46_condition(
    nodes: &mut Nodes,
    order: &Order,
    taken: &Taken,
    magic_prompt_lora: Option<&(String, f64)>,
) -> Value {
    let settings = order.settings;
    let use_magic =
        order.edit_options.use_magic_prompt() && !crate::prompt::is_structured_json(order.positive);
    let prompt_text = if use_magic && let Some((lora_name, strength_clip)) = magic_prompt_lora {
        nodes.add(
            "magic-prompt-lora",
            "LoraLoader",
            json!({
                "model": link("model", 0),
                "clip": taken.text_encoder,
                "lora_name": lora_name,
                "strength_model": 0.0,
                "strength_clip": strength_clip,
            }),
        );
        let mut mp = json!({
            "clip": link("magic-prompt-lora", 1),
            "prompt": order.positive,
            "seed": order.seed,
            "max_length": 2048,
            "temperature": 0.7,
            "top_k": 20,
            "top_p": 0.8,
        });
        if taken.pictures.is_empty() {
            mp["width"] = json!(settings.width);
            mp["height"] = json!(settings.height);
        } else {
            for (at, picture) in taken.pictures.iter().enumerate() {
                mp[format!("images.image{}", at + 1)] = picture.clone();
            }
        }
        nodes.add("magic-prompt", "Ideogram46MagicPrompt", mp);
        link("magic-prompt", 0)
    } else {
        json!(order.positive)
    };
    // Always encode with the untouched base CLIP (never the magic-prompt LoRA CLIP).
    nodes.add(
        "positive",
        "CLIPTextEncode",
        json!({"text": prompt_text, "clip": taken.text_encoder}),
    );
    let mut conditioning = link("positive", 0);
    for (at, picture) in taken.pictures.iter().enumerate() {
        let n = at + 1;
        let fit_id = format!("fit-{n}");
        nodes.add(
            &fit_id,
            "ResizeImageMaskNode",
            json!({
                "input": picture,
                "resize_type": "stretch to multiple",
                "resize_type.multiple": 32,
                "scale_method": "lanczos",
            }),
        );
        let encode_id = format!("encode-{n}");
        nodes.add(
            &encode_id,
            "VAEEncode",
            json!({"pixels": link(&fit_id, 0), "vae": taken.vae}),
        );
        let ref_id = format!("ref-{n}");
        nodes.add(
            &ref_id,
            "ReferenceLatent",
            json!({"conditioning": conditioning, "latent": link(&encode_id, 0)}),
        );
        conditioning = link(&ref_id, 0);
    }
    conditioning
}

/// Ideogram 4.6 graph: conditioning, `EmptyFlux2LatentImage`, `BasicGuider` +
/// `Ideogram4Scheduler(mu=1.25, std=2.25, alpha=0.25)`, `VAEDecode`, and optional
/// `Ideogram46Snapback` preserving unedited pixels against picture 1.
fn ideogram46_edit(
    nodes: &mut Nodes,
    order: &Order,
    taken: &Taken,
    magic_prompt_lora: Option<&(String, f64)>,
) {
    let settings = order.settings;
    let conditioning = ideogram46_condition(nodes, order, taken, magic_prompt_lora);
    nodes.add(
        "latent",
        "EmptyFlux2LatentImage",
        json!({"width": settings.width, "height": settings.height, "batch_size": 1}),
    );
    nodes.add(
        "sigmas",
        "Ideogram4Scheduler",
        json!({
            "steps": settings.steps,
            "width": settings.width,
            "height": settings.height,
            "mu": 1.25,
            "std": 2.25,
            "alpha": 0.25,
        }),
    );
    nodes.add("noise", "RandomNoise", json!({"noise_seed": order.seed}));
    nodes.add(
        "sampler",
        "KSamplerSelect",
        json!({"sampler_name": settings.sampler}),
    );
    nodes.add(
        "guider",
        "BasicGuider",
        json!({"model": taken.weights, "conditioning": conditioning}),
    );
    nodes.add(
        "sample",
        "SamplerCustomAdvanced",
        json!({
            "noise": link("noise", 0),
            "guider": link("guider", 0),
            "sampler": link("sampler", 0),
            "sigmas": link("sigmas", 0),
            "latent_image": link("latent", 0),
        }),
    );
    nodes.add(
        "decode",
        "VAEDecode",
        json!({"samples": link("sample", 0), "vae": taken.vae}),
    );
    let picture = if let Some(first) = taken.pictures.first()
        && order.edit_options.use_snapback()
    {
        nodes.add(
            "snapback",
            "Ideogram46Snapback",
            json!({
                "image": link("decode", 0),
                "reference": first,
                "change_threshold": 15.0,
                "blur": 8.0,
                "feather": 60.0,
                "shade_match": true,
            }),
        );
        link("snapback", 0)
    } else {
        link("decode", 0)
    };
    nodes.add(PICTURE, "PreviewImage", json!({"images": picture}));
}

/// The conditioning of Qwen-Image 2.1: its prompt and pictures at the resolution of the size
/// of the order. With pictures the node makes the latent, of the shape of the first; without,
/// the latent is of the size of the order.
fn qwen_condition(nodes: &mut Nodes, order: &Order, taken: Taken) -> Conditioned {
    let settings = order.settings;
    nodes.add(
        "cache",
        "QwenImage21Cache",
        json!({"model": taken.weights, "device": "auto", "dtype": "default"}),
    );
    // an empty negative would lead away from nothing: the makers of the model write a space
    // where the guidance is not 1
    let unguided = (settings.cfg - 1.0).abs() < f64::EPSILON;
    let side = (u64::from(settings.width) * u64::from(settings.height)).isqrt();
    let mut text = json!({
        "clip": taken.text_encoder,
        "prompt": order.positive,
        "negative_prompt": if unguided { "" } else { " " },
        "resolution": side,
    });
    let alone = taken.pictures.is_empty();
    if !alone {
        text["vae"] = taken.vae;
    }
    for (at, picture) in taken.pictures.into_iter().enumerate() {
        text[format!("images.image_{}", at + 1)] = picture;
    }
    nodes.add("condition", "TextEncodeQwenImage21", text);
    let latent = if alone {
        nodes.add(
            "latent",
            "EmptyLatentImage",
            json!({"width": settings.width, "height": settings.height, "batch_size": 1}),
        );
        link("latent", 0)
    } else {
        link("condition", 2)
    };
    Conditioned {
        weights: link("cache", 0),
        positive: link("condition", 0),
        negative: link("condition", 1),
        latent,
    }
}

/// The conditioning of `MiniMax` H3-Image and P-Image-OSS: the prompt and the pictures, at the
/// size of the order, whose latent the node makes, unguided by a negative.
fn h3_condition(nodes: &mut Nodes, family: Family, order: &Order, taken: Taken) -> Conditioned {
    let settings = order.settings;
    let p_image = family == Family::PH3Image;
    let mut condition = json!({
        "clip": taken.text_encoder,
        "vae": taken.vae,
        "prompt": order.positive,
        "width": settings.width,
        "height": settings.height,
    });
    for (at, mut picture) in taken.pictures.into_iter().enumerate() {
        // H3-Image takes each on its grid, as its workflow brings it
        if !p_image {
            let id = format!("fit-{}", at + 1);
            nodes.add(
                &id,
                "ResizeImageMaskNode",
                json!({"input": picture, "resize_type": "scale to multiple",
                       "resize_type.multiple": 32, "scale_method": "area"}),
            );
            picture = link(&id, 0);
        }
        condition[format!("images.image_{}", at + 1)] = picture;
    }
    let class = if p_image {
        "PH3ImageConditioning"
    } else {
        "MiniMaxH3ImageConditioning"
    };
    nodes.add("condition", class, condition);
    nodes.add(
        "negative",
        "ConditioningZeroOut",
        json!({"conditioning": link("condition", 0)}),
    );
    // P-Image-OSS is sampled on the model shifted at 1.0 both ways, as its makers say
    let weights = if p_image {
        nodes.add(
            "shift",
            "MiniMaxH3SigmaShift",
            json!({"model": taken.weights, "shift_video": 1.0, "shift_audio": 1.0}),
        );
        link("shift", 0)
    } else {
        taken.weights
    };
    Conditioned {
        weights,
        positive: link("condition", 0),
        negative: link("negative", 0),
        latent: link("condition", 1),
    }
}

/// Samples what `conditioned` says with the seed and the settings of `order`, along the
/// sigmas `model` writes down or the steps of its scheduler, as `sample`.
fn sample(nodes: &mut Nodes, model: &Model, order: &Order, conditioned: &Conditioned) {
    let settings = order.settings;
    match &model.sigmas {
        Some(sigmas) => {
            let written: Vec<String> = sigmas.iter().map(f64::to_string).collect();
            nodes.add(
                "sigmas",
                "ManualSigmas",
                json!({"sigmas": written.join(", ")}),
            );
        }
        None => nodes.add(
            "sigmas",
            "BasicScheduler",
            json!({"model": conditioned.weights, "scheduler": settings.scheduler,
                   "steps": settings.steps, "denoise": 1.0}),
        ),
    }
    nodes.add("noise", "RandomNoise", json!({"noise_seed": order.seed}));
    nodes.add(
        "sampler",
        "KSamplerSelect",
        json!({"sampler_name": settings.sampler}),
    );
    nodes.add(
        "guider",
        "CFGGuider",
        json!({"model": conditioned.weights, "positive": conditioned.positive,
               "negative": conditioned.negative, "cfg": settings.cfg}),
    );
    nodes.add(
        "sample",
        "SamplerCustomAdvanced",
        json!({
            "noise": link("noise", 0),
            "guider": link("guider", 0),
            "sampler": link("sampler", 0),
            "sigmas": link("sigmas", 0),
            "latent_image": conditioned.latent,
        }),
    );
}

/// How the picture is cropped around what the mask paints and stitched back
/// (`InpaintCropImproved`): to the 1024x1024 SDXL draws best, as the node's README says, with
/// the context its example for Stable Diffusion takes, and nothing the mask does not paint
/// changed (no blending beyond it, no holes filled, no growing).
fn crop_settings() -> Value {
    json!({
        "downscale_algorithm": "bilinear",
        "upscale_algorithm": "bicubic",
        "preresize": false,
        "preresize_mode": "ensure minimum resolution",
        "preresize_min_width": 1024,
        "preresize_min_height": 1024,
        "preresize_max_width": 16384,
        "preresize_max_height": 16384,
        "mask_fill_holes": false,
        "mask_expand_pixels": 0,
        "mask_invert": false,
        "mask_blend_pixels": 0,
        "mask_hipass_filter": 0.1,
        "extend_for_outpainting": false,
        "extend_up_factor": 1.0,
        "extend_down_factor": 1.0,
        "extend_left_factor": 1.0,
        "extend_right_factor": 1.0,
        "context_from_mask_extend_factor": 2.0,
        "output_resize_to_target_size": true,
        "output_target_width": 1024,
        "output_target_height": 1024,
        "output_padding": "32",
        "device_mode": "cpu (compatible)",
    })
}

/// The graph that draws `picture` again where `mask` paints (each by the name `LoadImage`
/// loads it by, the mask white where it paints), with `model`, a model of SDXL, as `order`
/// tells, at `strength` (the share of its schedule): the part the mask paints is cropped with
/// its context, drawn again at the size SDXL draws best, conditioned on it as an inpaint and
/// led by the mask (`DifferentialDiffusion`), and stitched back into the picture.
///
/// # Errors
///
/// As [`graph`], and when `model` is not of SDXL.
pub fn inpaint(
    catalog: &Catalog,
    model: &Model,
    order: &Order,
    picture: &str,
    mask: &str,
    strength: f64,
    listed: &dyn Fn(&str) -> Option<String>,
) -> Result<Value, String> {
    if model.family != Family::Sdxl {
        return Err(format!(
            "`{}` is not of sdxl, which draws an inpaint",
            model.id
        ));
    }
    let files = Files::of(catalog, model, listed)?;
    let way = Way::of(model.family);
    let mut nodes = Nodes::default();
    let (weights, text_encoder, vae) = files.load(&way, &mut nodes)?;
    let (weights, text_encoder) = user_loras(&mut nodes, &way, order.loras, weights, text_encoder);
    let settings = order.settings;
    nodes.add(
        "differential",
        "DifferentialDiffusion",
        json!({"model": weights}),
    );
    let weights = link("differential", 0);
    encode(&mut nodes, order, settings.cfg, &text_encoder);
    nodes.add("picture-1", "LoadImage", json!({"image": picture}));
    nodes.add(
        "mask",
        "LoadImageMask",
        json!({"image": mask, "channel": "red"}),
    );
    let mut crop = crop_settings();
    crop["image"] = link("picture-1", 0);
    crop["mask"] = link("mask", 0);
    nodes.add("crop", "InpaintCropImproved", crop);
    nodes.add(
        "condition",
        "InpaintModelConditioning",
        json!({"positive": link("positive", 0), "negative": link("negative", 0), "vae": vae,
               "pixels": link("crop", 1), "mask": link("crop", 2), "noise_mask": true}),
    );
    nodes.add(
        "sigmas",
        "BasicScheduler",
        json!({"model": weights, "scheduler": settings.scheduler, "steps": settings.steps,
               "denoise": strength}),
    );
    nodes.add("noise", "RandomNoise", json!({"noise_seed": order.seed}));
    nodes.add(
        "sampler",
        "KSamplerSelect",
        json!({"sampler_name": settings.sampler}),
    );
    nodes.add(
        "guider",
        "CFGGuider",
        json!({"model": weights, "positive": link("condition", 0),
               "negative": link("condition", 1), "cfg": settings.cfg}),
    );
    nodes.add(
        "sample",
        "SamplerCustomAdvanced",
        json!({
            "noise": link("noise", 0),
            "guider": link("guider", 0),
            "sampler": link("sampler", 0),
            "sigmas": link("sigmas", 0),
            "latent_image": link("condition", 2),
        }),
    );
    nodes.add(
        "decode",
        "VAEDecode",
        json!({"samples": link("sample", 0), "vae": vae}),
    );
    nodes.add(
        "stitch",
        "InpaintStitchImproved",
        json!({"stitcher": link("crop", 0), "inpainted_image": link("decode", 0)}),
    );
    nodes.add(
        PICTURE,
        "PreviewImage",
        json!({"images": link("stitch", 0)}),
    );
    Ok(Value::Object(nodes.0))
}

/// Source picture, its original dimensions, and denoise strength for SDXL image-to-image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Img2Img<'a> {
    pub picture: &'a str,
    pub source_size: (u32, u32),
    pub denoise: f64,
}

fn finish_pass(
    nodes: &mut Nodes,
    order: &Order,
    latent: &Value,
    vae: Value,
    tiny: Option<&str>,
    pass: Pass,
) -> Result<(), String> {
    let settings = order.settings;
    let (sigmas, sampled) = match pass {
        Pass::Gacha => {
            let cut = order
                .gacha
                .ok_or("a gacha without the share of its drafts")?
                .cut;
            let step = share(cut, settings.steps);
            nodes.add(
                "cut",
                "SplitSigmas",
                json!({"sigmas": link("sigmas", 0), "step": step}),
            );
            (link("cut", 0), 1)
        }
        Pass::Final => (link("sigmas", 0), 0),
    };
    nodes.add(
        "sample",
        "SamplerCustomAdvanced",
        json!({
            "noise": link("noise", 0),
            "guider": link("guider", 0),
            "sampler": link("sampler", 0),
            "sigmas": sigmas,
            "latent_image": latent,
        }),
    );
    let decoder = match (pass, tiny) {
        (Pass::Gacha, Some(tiny)) => {
            nodes.add("tiny-vae", "VAELoader", json!({"vae_name": tiny}));
            link("tiny-vae", 0)
        }
        _ => vae,
    };
    nodes.add(
        "decode",
        "VAEDecode",
        json!({"samples": link("sample", sampled), "vae": decoder}),
    );
    let mut picture = link("decode", 0);
    let (width, height) = picture::within(settings.width, settings.height);
    if pass == Pass::Gacha && (width, height) != (settings.width, settings.height) {
        nodes.add(
            "shrink",
            "ImageScale",
            json!({
                "image": picture,
                "upscale_method": "area",
                "width": width,
                "height": height,
                "crop": "disabled",
            }),
        );
        picture = link("shrink", 0);
    }
    nodes.add(PICTURE, "PreviewImage", json!({"images": picture}));
    Ok(())
}

/// The graph that redraws `source.picture` with `model` (SDXL family only) at `source.denoise`.
///
/// Inserts an `ImageScale` (`lanczos`) node only when the target size differs from
/// `source.source_size`. Supports both [`Pass::Final`] and [`Pass::Gacha`] (`SplitSigmas` +
/// `denoised_output` + optional TAESD + 384px shrink).
///
/// # Errors
///
/// As [`graph`], and when `model` is not of SDXL.
pub fn img2img(
    catalog: &Catalog,
    model: &Model,
    order: &Order,
    source: Img2Img<'_>,
    pass: Pass,
    listed: &dyn Fn(&str) -> Option<String>,
) -> Result<Value, String> {
    if model.family != Family::Sdxl {
        return Err(format!(
            "`{}` is not of sdxl, which draws an img2img",
            model.id
        ));
    }
    let files = Files::of(catalog, model, listed)?;
    let way = Way::of(model.family);
    let mut nodes = Nodes::default();
    let (weights, text_encoder, vae) = files.load(&way, &mut nodes)?;
    let (weights, text_encoder) = user_loras(&mut nodes, &way, order.loras, weights, text_encoder);
    let settings = order.settings;
    encode(&mut nodes, order, settings.cfg, &text_encoder);
    nodes.add("picture-1", "LoadImage", json!({"image": source.picture}));
    let pixels = if (settings.width, settings.height) == source.source_size {
        link("picture-1", 0)
    } else {
        nodes.add(
            "resize",
            "ImageScale",
            json!({
                "image": link("picture-1", 0),
                "upscale_method": "lanczos",
                "width": settings.width,
                "height": settings.height,
                "crop": "disabled",
            }),
        );
        link("resize", 0)
    };
    nodes.add(
        "encode",
        "VAEEncode",
        json!({"pixels": pixels, "vae": vae.clone()}),
    );
    nodes.add(
        "sigmas",
        "BasicScheduler",
        json!({
            "model": weights,
            "scheduler": settings.scheduler,
            "steps": settings.steps,
            "denoise": source.denoise,
        }),
    );
    nodes.add("noise", "RandomNoise", json!({"noise_seed": order.seed}));
    nodes.add(
        "sampler",
        "KSamplerSelect",
        json!({"sampler_name": settings.sampler}),
    );
    let (positive, negative) = apply_controlnets(
        &mut nodes,
        order.controlnets,
        link("positive", 0),
        link("negative", 0),
        &vae,
    );
    nodes.add(
        "guider",
        "CFGGuider",
        json!({
            "model": weights,
            "positive": positive,
            "negative": negative,
            "cfg": settings.cfg,
        }),
    );
    finish_pass(
        &mut nodes,
        order,
        &link("encode", 0),
        vae,
        files.tiny.as_deref(),
        pass,
    )?;
    Ok(Value::Object(nodes.0))
}

/// The graph that has `tool` of `catalog` do its work on `picture` (as `LoadImage` loads it),
/// with the settings of its makers' reference: Kandinsky `ImageSR` makes it twice as large (at
/// creativity 4 of 8, its tiles overlapping by a quarter, its weights as they are), BEN3 takes
/// its background out, leaving it transparent. `listed` names a file as [`graph`] says.
///
/// # Errors
///
/// Tells which file of the tool is not there.
pub fn tool(
    catalog: &Catalog,
    tool: &Tool,
    picture: &str,
    listed: &dyn Fn(&str) -> Option<String>,
) -> Result<Value, String> {
    tool_with(
        catalog,
        tool,
        picture,
        &crate::orders::ToolOptions::default(),
        listed,
    )
}

/// Builds a single-image tool graph (`KandinskyImageSr` or `Ben3`) with optional custom
/// [`crate::orders::ToolOptions`] (`background` for cutout; `scale` and `creativity` for upscale).
///
/// # Errors
///
/// Tells which file of the tool is not there, or if `tool` is not a single-image tool.
pub fn tool_with(
    catalog: &Catalog,
    tool: &Tool,
    picture: &str,
    options: &crate::orders::ToolOptions,
    listed: &dyn Fn(&str) -> Option<String>,
) -> Result<Value, String> {
    // the name each file of a role goes by in its loader's list
    let named = |role: Role| -> Result<String, String> {
        let path = tool
            .files
            .iter()
            .map(|used| used.path.as_str())
            .find(|path| catalog.file(path).is_some_and(|file| file.role == role))
            .ok_or_else(|| format!("`{}` loads no file of the role {role:?}", tool.id))?;
        listed(path).ok_or_else(|| format!("ComfyUI does not have {path}"))
    };
    let mut nodes = Nodes::default();
    nodes.add("load", "LoadImage", json!({"image": picture}));
    let made = match tool.kind {
        ToolKind::KandinskyImageSr => {
            let factor = options.scale.unwrap_or(2).to_string();
            let creativity = options.creativity.unwrap_or(4);
            nodes.add(
                "model",
                "KandinskySRModelLoader",
                json!({"model_name": named(Role::Model)?, "weight_dtype": "default"}),
            );
            nodes.add("vae", "VAELoader", json!({"vae_name": named(Role::Vae)?}));
            nodes.add(
                "upscale",
                "KandinskySRUpscale",
                json!({
                    "sr_model": link("model", 0),
                    "vae": link("vae", 0),
                    "image": link("load", 0),
                    "upscale_factor": factor,
                    "creativity": creativity,
                    "overlap": 0.25,
                    "tile_batch_size": 1,
                }),
            );
            "upscale"
        }
        ToolKind::Ben3 => {
            let background = options.background.unwrap_or_default().as_str();
            nodes.add(
                "cutout",
                "BEN3RemoveBackground",
                json!({
                    "image": link("load", 0),
                    "model_name": named(Role::Model)?,
                    "background": background,
                    "batch_size": 1,
                    "precision": "fp16",
                }),
            );
            "cutout"
        }
        ToolKind::Sam3dBody
        | ToolKind::MiniminiH3Turnaround
        | ToolKind::VggtGeometry
        | ToolKind::Trellis2
        | ToolKind::Hunyuan3d
        | ToolKind::UniRig
        | ToolKind::MakeItAnimatable => {
            return Err(format!(
                "`{}` uses its dedicated pipeline graph, not the single-image tool graph",
                tool.id
            ));
        }
    };
    nodes.add(PICTURE, "PreviewImage", json!({"images": link(made, 0)}));
    Ok(Value::Object(nodes.0))
}

/// Resolves all tool files of `role` through `listed` as `(catalog_path, comfyui_name)` pairs.
fn tool_files(
    catalog: &Catalog,
    tool: &Tool,
    role: Role,
    listed: &dyn Fn(&str) -> Option<String>,
) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for used in &tool.files {
        let path = used.path.as_str();
        if catalog.file(path).is_some_and(|file| file.role == role) {
            let name = listed(path).ok_or_else(|| format!("ComfyUI does not have {path}"))?;
            out.push((path.to_owned(), name));
        }
    }
    if out.is_empty() {
        return Err(format!("`{}` loads no file of the role {role:?}", tool.id));
    }
    Ok(out)
}

/// Resolves a single tool file of `role` through `listed`.
fn tool_file(
    catalog: &Catalog,
    tool: &Tool,
    role: Role,
    listed: &dyn Fn(&str) -> Option<String>,
) -> Result<String, String> {
    Ok(tool_files(catalog, tool, role, listed)?
        .into_iter()
        .next()
        .expect("tool_files returns non-empty")
        .1)
}

/// Verbatim prompt from `pablodawson/MiniMax-H3-360-Orbit-LoRA` README for 360-degree frozen-time
/// camera orbits.
pub const TURNAROUND_360_PROMPT: &str = "One frozen instant. Only the camera moves. In a continuous 360 orbit. \
Preserve every person and object in exactly the same world position, orientation, shape and pose throughout the shot. \
Airborne objects remain suspended at the captured height and angle: no wobbling, shaking, spinning, drifting, falling or continued action. \
Keep faces, hands, clothing, liquids and the background motionless while retaining their natural appearance. \
Camera parallax is the only source of apparent movement. No cuts, zoom, morphing or added objects.";

/// The ComfyUI `v0.47.1` core graph for SAM 3D Body (`comfy_extras/nodes_sam3d_body.py`):
/// loads `detection/<model_file>` with `SAM3DBody_Loader`, predicts MHR pose via
/// `SAM3DBody_Predict`, exports an OpenPose-18 3D skeleton GLB (`BuildPoseFile` -> `SaveGLB`,
/// emitted under history `"3d"`), and renders a 2D `OpenPose` preview (`SAM3DBody_Render` ->
/// `PreviewImage`).
///
/// # Errors
///
/// Tells when `tool` is not `Sam3dBody` or a required model file is missing.
pub fn sam3d_body(
    catalog: &Catalog,
    tool: &Tool,
    picture: &str,
    listed: &dyn Fn(&str) -> Option<String>,
) -> Result<Value, String> {
    if tool.kind != ToolKind::Sam3dBody {
        return Err(format!("`{}` is not a sam-3d-body tool", tool.id));
    }
    let model_file = tool_file(catalog, tool, Role::Model, listed)?;
    let mut nodes = Nodes::default();
    nodes.add("load", "LoadImage", json!({"image": picture}));
    nodes.add(
        "model",
        "SAM3DBody_Loader",
        json!({"model_file": model_file}),
    );
    nodes.add(
        "predict",
        "SAM3DBody_Predict",
        json!({
            "sam3d_body_model": link("model", 0),
            "image": link("load", 0),
            "run_hand_refinement": true,
            "fov": 0.0,
            "batch_size": 1,
        }),
    );
    nodes.add(
        "pose-file",
        "BuildPoseFile",
        json!({
            "pose_data": link("predict", 0),
            "format": "glb",
            "format.mesh_style": "openpose",
            "format.bone_smooth_window": 0,
            "format.mesh_style.marker_radius_m": 0.01,
            "format.mesh_style.stick_radius_m": 0.008,
            "format.mesh_style.include_hands": false,
            "format.mesh_style.hand_marker_radius_m": 0.005,
            "format.mesh_style.hand_stick_radius_m": 0.003,
            "format.mesh_style.face_style": "disabled",
            "format.mesh_style.face_marker_radius_m": 0.0,
            "fps": 24.0,
            "camera_translation": "off",
            "track_index": 0,
        }),
    );
    nodes.add(
        "save-pose",
        "SaveGLB",
        json!({
            "mesh": link("pose-file", 0),
            "filename_prefix": "image-desk-sam3d",
        }),
    );
    nodes.add(
        "render",
        "SAM3DBody_Render",
        json!({
            "pose_data": link("predict", 0),
            "background": link("load", 0),
            "width": 0,
            "height": 0,
            "render_style": "openpose_2d",
            "render_style.marker_radius_px": 4,
            "render_style.stick_width_px": 4,
            "render_style.limb_alpha": 0.6,
            "render_style.face_style": "disabled",
            "render_style.hand_style": "disabled",
            "render_style.person_palette_falloff": 0.6,
        }),
    );
    nodes.add(
        PICTURE,
        "PreviewImage",
        json!({"images": link("render", 0)}),
    );
    Ok(Value::Object(nodes.0))
}

/// Wires MiniMax-H3 sampling, video decoding, `SaveVideo` (MP4), and `PreviewImage`.
fn wire_turnaround_sampling(nodes: &mut Nodes, seed: u64) {
    nodes.add(
        "sigmas",
        "BasicScheduler",
        json!({
            "model": link("lora", 0),
            "scheduler": "simple",
            "steps": 28,
            "denoise": 1.0,
        }),
    );
    nodes.add(
        "sampler",
        "KSamplerSelect",
        json!({"sampler_name": "euler"}),
    );
    nodes.add("noise", "RandomNoise", json!({"noise_seed": seed}));
    nodes.add(
        "guider",
        "BasicGuider",
        json!({
            "model": link("lora", 0),
            "conditioning": link("condition", 0),
        }),
    );
    nodes.add(
        "sample",
        "SamplerCustomAdvanced",
        json!({
            "noise": link("noise", 0),
            "guider": link("guider", 0),
            "sampler": link("sampler", 0),
            "sigmas": link("sigmas", 0),
            "latent_image": link("condition", 1),
        }),
    );
    nodes.add(
        "decode",
        "VAEDecode",
        json!({
            "samples": link("sample", 0),
            "vae": link("vae", 0),
        }),
    );
    nodes.add(
        "create-video",
        "CreateVideo",
        json!({
            "images": link("decode", 0),
            "fps": 24.0,
        }),
    );
    nodes.add(
        "video",
        "SaveVideo",
        json!({
            "video": link("create-video", 0),
            "filename_prefix": "image-desk-turnaround",
            "format": "mp4",
            "format.codec": "auto",
        }),
    );
    nodes.add(
        PICTURE,
        "PreviewImage",
        json!({"images": link("decode", 0)}),
    );
}

/// The ComfyUI graph for MiniMini-H3 + 360-degree Orbit LoRA (`OrientLuna/ComfyUI-OrbitX2V` +
/// ComfyUI `v0.47.1` core `nodes_minimax_h3.py` & `nodes_video.py`): optionally runs
/// `BEN3RemoveBackground`, loads `OrbitX2VLoadH3UNET` + `LoraLoaderModelOnly` + `CLIPLoader`
/// (`minimax`) + `VAELoader`, generates a 73-frame 768x768 360-degree orbit via
/// `MiniMaxH3ImageToVideo` + `SamplerCustomAdvanced` + `VAEDecode`, saves `turnaround.mp4` via
/// `CreateVideo` + `SaveVideo`, and outputs the decoded frame batch via `PreviewImage`.
///
/// # Errors
///
/// Tells when `tool` is not `MiniminiH3Turnaround`, `frame_count` is out of `8..=16`, or a
/// required model file is missing.
pub fn turnaround_360(
    catalog: &Catalog,
    tool: &Tool,
    picture: &str,
    frame_count: u32,
    cutout_tool: Option<&Tool>,
    listed: &dyn Fn(&str) -> Option<String>,
) -> Result<Value, String> {
    turnaround_360_with_seed(catalog, tool, picture, frame_count, cutout_tool, 42, listed)
}

/// Same as [`turnaround_360`], using an explicit `seed` for `RandomNoise`.
///
/// # Errors
///
/// Tells when `tool` is not `MiniminiH3Turnaround`, `frame_count` is out of `8..=16`, or a
/// required model file is missing.
pub fn turnaround_360_with_seed(
    catalog: &Catalog,
    tool: &Tool,
    picture: &str,
    frame_count: u32,
    cutout_tool: Option<&Tool>,
    seed: u64,
    listed: &dyn Fn(&str) -> Option<String>,
) -> Result<Value, String> {
    if tool.kind != ToolKind::MiniminiH3Turnaround {
        return Err(format!(
            "`{}` is not a minimini-h3-turnaround tool",
            tool.id
        ));
    }
    if !(8..=16).contains(&frame_count) {
        return Err(format!(
            "frame_count {frame_count} must be between 8 and 16"
        ));
    }
    let unet_name = tool_file(catalog, tool, Role::Model, listed)?;
    let lora_name = tool_file(catalog, tool, Role::Lora, listed)?;
    let clip_name = tool_file(catalog, tool, Role::TextEncoder, listed)?;
    let vae_name = tool_file(catalog, tool, Role::Vae, listed)?;
    let mut nodes = Nodes::default();
    nodes.add("load", "LoadImage", json!({"image": picture}));
    let source_image = if let Some(ben3) = cutout_tool {
        if ben3.kind != ToolKind::Ben3 {
            return Err(format!("`{}` is not a ben3 cutout tool", ben3.id));
        }
        let ben3_model = tool_file(catalog, ben3, Role::Model, listed)?;
        nodes.add(
            "cutout",
            "BEN3RemoveBackground",
            json!({
                "image": link("load", 0),
                "model_name": ben3_model,
                "background": "transparent",
                "batch_size": 1,
                "precision": "fp16",
            }),
        );
        link("cutout", 0)
    } else {
        link("load", 0)
    };
    nodes.add(
        "unet",
        "OrbitX2VLoadH3UNET",
        json!({"unet_name": unet_name, "weight_dtype": "default"}),
    );
    nodes.add(
        "lora",
        "LoraLoaderModelOnly",
        json!({
            "model": link("unet", 0),
            "lora_name": lora_name,
            "strength_model": 1.0,
        }),
    );
    nodes.add(
        "clip",
        "CLIPLoader",
        json!({
            "clip_name": clip_name,
            "type": "minimax",
            "device": "default",
        }),
    );
    nodes.add("vae", "VAELoader", json!({"vae_name": vae_name}));
    nodes.add(
        "condition",
        "MiniMaxH3ImageToVideo",
        json!({
            "clip": link("clip", 0),
            "vae": link("vae", 0),
            "prompt": TURNAROUND_360_PROMPT,
            "width": 768,
            "height": 768,
            "length": 73,
            "first_frame": source_image.clone(),
            "last_frame": source_image,
        }),
    );
    wire_turnaround_sampling(&mut nodes, seed);
    Ok(Value::Object(nodes.0))
}

/// The ComfyUI graph for VGGT multiview camera and depth estimation (`Alexankharin/camera-comfyUI`
/// `VideoPoseEstimator`): batches `frames` via `LoadImage` + `ImageBatch` and runs
/// `VideoPoseEstimator` (which internally loads `facebook/VGGT-1B`).
///
/// # Errors
///
/// Tells when `tool` is not `VggtGeometry` or `frames` is empty.
pub fn vggt_estimate(
    _catalog: &Catalog,
    tool: &Tool,
    frames: &[String],
    _listed: &dyn Fn(&str) -> Option<String>,
) -> Result<Value, String> {
    if tool.kind != ToolKind::VggtGeometry {
        return Err(format!("`{}` is not a vggt-geometry tool", tool.id));
    }
    if frames.is_empty() {
        return Err("vggt_estimate requires at least one frame".into());
    }
    let mut nodes = Nodes::default();
    let mut batch = {
        nodes.add("frame-1", "LoadImage", json!({"image": frames[0]}));
        link("frame-1", 0)
    };
    for (idx, frame) in frames.iter().enumerate().skip(1) {
        let load_id = format!("frame-{}", idx + 1);
        nodes.add(&load_id, "LoadImage", json!({"image": frame}));
        let batch_id = format!("batch-{}", idx + 1);
        nodes.add(
            &batch_id,
            "ImageBatch",
            json!({"image1": batch, "image2": link(&load_id, 0)}),
        );
        batch = link(&batch_id, 0);
    }
    let max_frames = u32::try_from(frames.len().min(64)).unwrap_or(64);
    nodes.add(
        "vggt",
        "VideoPoseEstimator",
        json!({
            "frames": batch,
            "max_frames": max_frames,
            "resolution": 518,
            "device": "auto",
        }),
    );
    Ok(Value::Object(nodes.0))
}

/// Picks up to 4 cardinal view indices `(slot_name, image_index)` from an ordered turnaround
/// frame slice for `Hunyuan3Dv2ConditioningMultiView`.
fn cardinal_views(count: usize) -> Vec<(&'static str, usize)> {
    match count {
        0 => Vec::new(),
        1 => vec![("front", 0)],
        2 => vec![("front", 0), ("back", 1)],
        3 => vec![("front", 0), ("left", 1), ("back", 2)],
        _ => vec![
            ("front", 0),
            ("left", count / 4),
            ("back", count / 2),
            ("right", (count * 3) / 4),
        ],
    }
}

/// Resolves TRELLIS.2's shape and texture VAE filenames from `tool`'s `Role::Vae` files.
fn trellis2_vaes(
    catalog: &Catalog,
    tool: &Tool,
    listed: &dyn Fn(&str) -> Option<String>,
) -> Result<(String, String), String> {
    let vaes = tool_files(catalog, tool, Role::Vae, listed)?;
    if vaes.len() < 2 {
        return Err(format!(
            "`{}` requires both shape and texture VAE files",
            tool.id
        ));
    }
    let shape = vaes
        .iter()
        .find(|(path, _)| path.to_ascii_lowercase().contains("shape"))
        .unwrap_or(&vaes[0])
        .1
        .clone();
    let texture = vaes
        .iter()
        .find(|(path, _)| path.to_ascii_lowercase().contains("texture"))
        .or_else(|| vaes.iter().find(|(_, name)| *name != shape))
        .unwrap_or(&vaes[1])
        .1
        .clone();
    Ok((shape, texture))
}

/// Adds ComfyUI `v0.47.1` core TRELLIS.2 Stage 1 (structure) + Stage 2 (shape) + Stage 3
/// (texture) + postprocess (`MeshSmoothNormals` + `PaintMesh` + `SaveGLB`) nodes.
fn wire_trellis2_stages(nodes: &mut Nodes) {
    // Stage 1: sparse structure
    nodes.add(
        "empty-struct",
        "EmptyTrellis2LatentStructure",
        json!({"batch_size": 1}),
    );
    nodes.add(
        "struct-cfg",
        "CFGOverride",
        json!({
            "model": link("model", 0),
            "cfg": 1.0,
            "start_percent": 0.667,
            "end_percent": 1.0,
        }),
    );
    nodes.add(
        "struct-rescale",
        "RescaleCFG",
        json!({"model": link("struct-cfg", 0), "multiplier": 0.7}),
    );
    nodes.add(
        "struct-sampling",
        "ModelSamplingSD3",
        json!({"model": link("struct-rescale", 0), "shift": 5.0}),
    );
    nodes.add(
        "sample-struct",
        "KSampler",
        json!({
            "model": link("struct-sampling", 0),
            "positive": link("cond", 0),
            "negative": link("cond", 1),
            "latent_image": link("empty-struct", 0),
            "seed": 42,
            "steps": 12,
            "cfg": 7.5,
            "sampler_name": "euler",
            "scheduler": "normal",
            "denoise": 1.0,
        }),
    );
    nodes.add(
        "decode-struct",
        "VaeDecodeStructureTrellis2",
        json!({
            "samples": link("sample-struct", 0),
            "vae": link("shape-vae", 0),
            "resolution": "32",
        }),
    );
    // Stage 2: shape
    nodes.add(
        "shape-stage",
        "Trellis2ShapeStage",
        json!({
            "positive": link("cond", 0),
            "negative": link("cond", 1),
            "voxel": link("decode-struct", 0),
        }),
    );
    nodes.add(
        "shape-cfg",
        "CFGOverride",
        json!({
            "model": link("model", 0),
            "cfg": 1.0,
            "start_percent": 0.769,
            "end_percent": 1.0,
        }),
    );
    nodes.add(
        "shape-rescale",
        "RescaleCFG",
        json!({"model": link("shape-cfg", 0), "multiplier": 0.5}),
    );
    nodes.add(
        "sample-shape",
        "KSampler",
        json!({
            "model": link("shape-rescale", 0),
            "positive": link("shape-stage", 0),
            "negative": link("shape-stage", 1),
            "latent_image": link("shape-stage", 2),
            "seed": 42,
            "steps": 12,
            "cfg": 7.5,
            "sampler_name": "euler",
            "scheduler": "normal",
            "denoise": 1.0,
        }),
    );
    nodes.add(
        "decode-shape",
        "VaeDecodeShapeTrellis",
        json!({
            "samples": link("sample-shape", 0),
            "vae": link("shape-vae", 0),
        }),
    );
    wire_trellis2_texture(nodes);
}

fn wire_trellis2_texture(nodes: &mut Nodes) {
    // Stage 3: texture + smooth normals + vertex paint + SaveGLB
    nodes.add(
        "tex-stage",
        "Trellis2TextureStage",
        json!({
            "positive": link("shape-stage", 0),
            "negative": link("shape-stage", 1),
            "shape_latent": link("sample-shape", 0),
        }),
    );
    nodes.add(
        "sample-tex",
        "KSampler",
        json!({
            "model": link("model", 0),
            "positive": link("tex-stage", 0),
            "negative": link("tex-stage", 1),
            "latent_image": link("tex-stage", 2),
            "seed": 42,
            "steps": 12,
            "cfg": 1.0,
            "sampler_name": "euler",
            "scheduler": "normal",
            "denoise": 1.0,
        }),
    );
    nodes.add(
        "decode-tex",
        "VaeDecodeTextureTrellis",
        json!({
            "samples": link("sample-tex", 0),
            "vae": link("texture-vae", 0),
            "shape_subdivides": link("decode-shape", 1),
        }),
    );
    nodes.add(
        "smooth",
        "MeshSmoothNormals",
        json!({
            "mesh": link("decode-shape", 0),
            "crease_angle": 180.0,
        }),
    );
    nodes.add(
        "paint",
        "PaintMesh",
        json!({
            "mesh": link("smooth", 0),
            "voxel_colors": link("decode-tex", 0),
        }),
    );
    nodes.add(
        "mesh",
        "SaveGLB",
        json!({
            "mesh": link("paint", 0),
            "filename_prefix": "image-desk-mesh",
        }),
    );
}

fn wire_trellis2(
    catalog: &Catalog,
    tool: &Tool,
    model_name: &str,
    image: &str,
    cutout_tool: Option<&Tool>,
    listed: &dyn Fn(&str) -> Option<String>,
    nodes: &mut Nodes,
) -> Result<(), String> {
    let clip_vision = tool_file(catalog, tool, Role::ClipVision, listed)?;
    let (shape_vae, texture_vae) = trellis2_vaes(catalog, tool, listed)?;
    nodes.add("img-1", "LoadImage", json!({"image": image}));
    let cond_image = if let Some(ben3) = cutout_tool {
        if ben3.kind != ToolKind::Ben3 {
            return Err(format!("`{}` is not a ben3 cutout tool", ben3.id));
        }
        let ben3_model = tool_file(catalog, ben3, Role::Model, listed)?;
        nodes.add(
            "cutout",
            "BEN3RemoveBackground",
            json!({
                "image": link("img-1", 0),
                "model_name": ben3_model,
                "background": "transparent",
                "batch_size": 1,
                "precision": "fp16",
            }),
        );
        nodes.add(
            "crop",
            "ImageCropToMask",
            json!({
                "images": link("cutout", 0),
                "masks": link("cutout", 1),
                "width": 1024,
                "height": 1024,
                "pad_factor": 1.0,
                "grow_mask": 0,
                "background": "#000000",
            }),
        );
        link("crop", 0)
    } else {
        link("img-1", 0)
    };
    nodes.add(
        "model",
        "UNETLoader",
        json!({"unet_name": model_name, "weight_dtype": "default"}),
    );
    nodes.add(
        "clip-vision",
        "CLIPVisionLoader",
        json!({"clip_name": clip_vision}),
    );
    nodes.add("shape-vae", "VAELoader", json!({"vae_name": shape_vae}));
    nodes.add("texture-vae", "VAELoader", json!({"vae_name": texture_vae}));
    nodes.add(
        "cond",
        "Trellis2Conditioning",
        json!({
            "clip_vision_model": link("clip-vision", 0),
            "image": cond_image,
        }),
    );
    wire_trellis2_stages(nodes);
    Ok(())
}

fn wire_hunyuan3d_sampling(nodes: &mut Nodes) {
    nodes.add(
        "guidance",
        "FluxGuidance",
        json!({"conditioning": link("cond", 0), "guidance": 3.5}),
    );
    nodes.add(
        "latent",
        "EmptyLatentHunyuan3Dv2",
        json!({"resolution": 3072, "batch_size": 1}),
    );
    nodes.add(
        "sample",
        "KSampler",
        json!({
            "model": link("sampling", 0),
            "positive": link("guidance", 0),
            "negative": link("cond", 1),
            "latent_image": link("latent", 0),
            "seed": 42,
            "steps": 20,
            "cfg": 4.0,
            "sampler_name": "euler",
            "scheduler": "normal",
            "denoise": 1.0,
        }),
    );
    nodes.add(
        "decode",
        "VAEDecodeHunyuan3D",
        json!({
            "samples": link("sample", 0),
            "vae": link("model", 2),
            "num_chunks": 8000,
            "octree_resolution": 256,
        }),
    );
    nodes.add(
        "voxel",
        "VoxelToMesh",
        json!({
            "voxel": link("decode", 0),
            "algorithm": "surface net",
            "threshold": 0.6,
        }),
    );
    nodes.add(
        "mesh",
        "SaveGLB",
        json!({"mesh": link("voxel", 0), "filename_prefix": "image-desk-mesh"}),
    );
}

fn wire_hunyuan3d(
    catalog: &Catalog,
    model_name: &str,
    images: &[String],
    cutout_tool: Option<&Tool>,
    listed: &dyn Fn(&str) -> Option<String>,
    nodes: &mut Nodes,
) -> Result<(), String> {
    nodes.add(
        "model",
        "ImageOnlyCheckpointLoader",
        json!({"ckpt_name": model_name}),
    );
    nodes.add(
        "sampling",
        "ModelSamplingAuraFlow",
        json!({"model": link("model", 0), "shift": 1.0}),
    );
    if images.len() == 1 {
        nodes.add("img-1", "LoadImage", json!({"image": images[0]}));
        let source = if let Some(ben3) = cutout_tool {
            if ben3.kind != ToolKind::Ben3 {
                return Err(format!("`{}` is not a ben3 cutout tool", ben3.id));
            }
            let ben3_model = tool_file(catalog, ben3, Role::Model, listed)?;
            nodes.add(
                "cutout",
                "BEN3RemoveBackground",
                json!({
                    "image": link("img-1", 0),
                    "model_name": ben3_model,
                    "background": "transparent",
                    "batch_size": 1,
                    "precision": "fp16",
                }),
            );
            link("cutout", 0)
        } else {
            link("img-1", 0)
        };
        nodes.add(
            "encode-1",
            "CLIPVisionEncode",
            json!({
                "clip_vision": link("model", 1),
                "image": source,
                "crop": "none",
            }),
        );
        nodes.add(
            "cond",
            "Hunyuan3Dv2Conditioning",
            json!({"clip_vision_output": link("encode-1", 0)}),
        );
    } else {
        let mut cond_inputs = serde_json::Map::new();
        for (slot, idx) in cardinal_views(images.len()) {
            let load_id = format!("img-{slot}");
            let enc_id = format!("encode-{slot}");
            nodes.add(&load_id, "LoadImage", json!({"image": images[idx]}));
            nodes.add(
                &enc_id,
                "CLIPVisionEncode",
                json!({
                    "clip_vision": link("model", 1),
                    "image": link(&load_id, 0),
                    "crop": "none",
                }),
            );
            cond_inputs.insert(slot.to_owned(), link(&enc_id, 0));
        }
        nodes.add(
            "cond",
            "Hunyuan3Dv2ConditioningMultiView",
            Value::Object(cond_inputs),
        );
    }
    wire_hunyuan3d_sampling(nodes);
    Ok(())
}

/// The ComfyUI `v0.47.1` core graph for 3D mesh generation:
/// - `ToolKind::Trellis2`: pure core `nodes_trellis2.py` + `nodes_mesh_postprocess.py` +
///   `SaveGLB` (`UNETLoader` + `CLIPVisionLoader` + shape/texture `VAELoader` -> 3-stage
///   structure/shape/texture sampling -> `MeshSmoothNormals` -> `PaintMesh` -> `SaveGLB`).
/// - `ToolKind::Hunyuan3d`: pure core `nodes_hunyuan3d.py` + `nodes_video_model.py` + `SaveGLB`
///   (`ImageOnlyCheckpointLoader` + `ModelSamplingAuraFlow` + `CLIPVisionEncode` ->
///   `Hunyuan3Dv2Conditioning` or `Hunyuan3Dv2ConditioningMultiView` -> `FluxGuidance` ->
///   `EmptyLatentHunyuan3Dv2` -> `KSampler` -> `VAEDecodeHunyuan3D` -> `VoxelToMesh` ->
///   `SaveGLB`).
///
/// # Errors
///
/// Tells when `tool` is not `Trellis2`/`Hunyuan3d`, `images` is empty, or a required model file
/// is missing.
pub fn mesh_3d(
    catalog: &Catalog,
    tool: &Tool,
    images: &[String],
    _cameras_json: Option<&str>,
    cutout_tool: Option<&Tool>,
    listed: &dyn Fn(&str) -> Option<String>,
) -> Result<Value, String> {
    if !matches!(tool.kind, ToolKind::Trellis2 | ToolKind::Hunyuan3d) {
        return Err(format!("`{}` is not a 3D mesh generation tool", tool.id));
    }
    if images.is_empty() {
        return Err("mesh_3d requires at least one image".into());
    }
    let model_name = tool_file(catalog, tool, Role::Model, listed)?;
    let mut nodes = Nodes::default();
    match tool.kind {
        ToolKind::Trellis2 => {
            wire_trellis2(
                catalog,
                tool,
                &model_name,
                &images[0],
                cutout_tool,
                listed,
                &mut nodes,
            )?;
        }
        ToolKind::Hunyuan3d => {
            wire_hunyuan3d(
                catalog,
                &model_name,
                images,
                cutout_tool,
                listed,
                &mut nodes,
            )?;
        }
        _ => unreachable!(),
    }
    Ok(Value::Object(nodes.0))
}

/// The ComfyUI graph for automatic 3D character rigging (`PozzettiAndrea/ComfyUI-UniRig` or
/// `speige/ComfyUI_Make-It-Animatable`): loads the uploaded `mesh_path` (relative to ComfyUI's
/// `input/` directory) and runs auto-rigging.
///
/// # Errors
///
/// Tells when `tool` is not `UniRig`/`MakeItAnimatable` or `mesh_path` is empty.
pub fn rig_3d(
    _catalog: &Catalog,
    tool: &Tool,
    mesh_path: &str,
    _listed: &dyn Fn(&str) -> Option<String>,
) -> Result<Value, String> {
    if !matches!(tool.kind, ToolKind::UniRig | ToolKind::MakeItAnimatable) {
        return Err(format!("`{}` is not a 3D auto-rigging tool", tool.id));
    }
    if mesh_path.trim().is_empty() {
        return Err("rig_3d requires a non-empty mesh path".into());
    }
    let mut nodes = Nodes::default();
    match tool.kind {
        ToolKind::UniRig => {
            nodes.add(
                "load-mesh",
                "UniRigLoadMesh",
                json!({
                    "source_folder": "input",
                    "file_path": mesh_path,
                }),
            );
            nodes.add(
                "model",
                "UniRigLoadModel",
                json!({
                    "precision": "auto",
                    "attn_backend": "auto",
                }),
            );
            nodes.add(
                "export",
                "UniRigAutoRig",
                json!({
                    "trimesh": link("load-mesh", 0),
                    "model": link("model", 0),
                    "skeleton_template": "mixamo",
                    "fbx_name": "image-desk-rigged",
                }),
            );
        }
        ToolKind::MakeItAnimatable => {
            nodes.add(
                "export",
                "MakeItAnimatableRig",
                json!({
                    "input_model_path": mesh_path,
                    "no_fingers": true,
                    "use_normals": false,
                    "weight_postprocess": true,
                }),
            );
        }
        _ => unreachable!(),
    }
    Ok(Value::Object(nodes.0))
}

/// What sets a family apart in drawing, besides the files of its model.
struct Way {
    /// The kind of text encoder `CLIPLoader` loads its text encoder as; `None` for a family
    /// whose text encoders come with the checkpoint of the model.
    text_encoder: Option<&'static str>,
    /// The node that makes the empty latent a picture starts from.
    empty_latent: &'static str,
    /// The user's LoRAs are applied to the text encoder as well (`LoraLoader`), not to the
    /// model alone (`LoraLoaderModelOnly`).
    lora_on_text_encoder: bool,
}

impl Way {
    const fn of(family: Family) -> Self {
        // A LoRA of SDXL trains its CLIP encoders too, and `<lora:name:w>` weighs both. Those of
        // the other families leave their language models alone: ComfyUI's own workflows load
        // them on the model alone.
        let (text_encoder, empty_latent, lora_on_text_encoder) = match family {
            Family::Sdxl => (None, "EmptyLatentImage", true),
            Family::Anima => (Some("stable_diffusion"), "EmptyLatentImage", false),
            Family::Krea2 => (Some("krea2"), "EmptyLatentImage", false),
            Family::MossImage => (Some("moss_image"), "EmptyFlux2LatentImage", false),
            // the edit models, whose latents their conditioning makes
            Family::MinimaxH3Image | Family::PH3Image => {
                (Some("minimax"), "EmptyLatentImage", false)
            }
            Family::QwenImage21 => (Some("qwen_image"), "EmptyLatentImage", false),
            Family::Ideogram46 => (Some("ideogram4"), "EmptyFlux2LatentImage", false),
        };
        Self {
            text_encoder,
            empty_latent,
            lora_on_text_encoder,
        }
    }
}

/// The files a model is drawn with, each by the name `ComfyUI` lists it by.
struct Files {
    /// The path of the model file inside `models/`, and its name.
    weights: (String, String),
    text_encoder: Option<String>,
    vae: Option<String>,
    /// The diffusion LoRA files, in their order, with their strengths.
    loras: Vec<(String, f64)>,
    /// The CLIP-only Magic Prompt LoRA (Ideogram 4.6), when configured and installed.
    magic_prompt_lora: Option<(String, f64)>,
    /// The tiny autoencoder that decodes a draft quickly, when `ComfyUI` has it.
    tiny: Option<String>,
}

impl Files {
    fn of(
        catalog: &Catalog,
        model: &Model,
        listed: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Self, String> {
        let mut weights = None;
        let mut text_encoder = None;
        let mut vae = None;
        let mut loras = Vec::new();
        let mut magic_prompt_lora = None;
        let mut tiny = None;
        for used in &model.files {
            let path = used.path.as_str();
            let file = catalog
                .file(path)
                .ok_or_else(|| format!("`{path}` is not in the catalog"))?;
            let Some(name) = listed(path) else {
                if used.optional {
                    continue;
                }
                return Err(format!("ComfyUI does not have `{path}`"));
            };
            let once = |slot: &mut Option<String>, what: &str| {
                if slot.replace(name.clone()).is_some() {
                    Err(format!("it loads more than one {what}"))
                } else {
                    Ok(())
                }
            };
            match file.role {
                Role::Model => weights = Some((path.to_owned(), name)),
                Role::TextEncoder => once(&mut text_encoder, "text encoder")?,
                Role::Vae => once(&mut vae, "VAE")?,
                Role::Lora if used.target == Some(LoraTarget::MagicPrompt) => {
                    if magic_prompt_lora
                        .replace((name, used.strength.unwrap_or(1.0)))
                        .is_some()
                    {
                        return Err("it loads more than one magic-prompt LoRA".into());
                    }
                }
                Role::Lora => loras.push((name, used.strength.unwrap_or(1.0))),
                // the encoder and the decoder of a pair go by the name they share
                Role::Taesd => {
                    tiny.get_or_insert(name);
                }
                Role::ControlNet | Role::ClipVision => {
                    return Err(format!(
                        "file `{path}`: a drawing model does not load a {:?} file directly",
                        file.role
                    ));
                }
            }
        }
        Ok(Self {
            weights: weights.ok_or("it loads no model file")?,
            text_encoder,
            vae,
            loras,
            magic_prompt_lora,
            tiny,
        })
    }

    /// Adds the loaders of the model with its LoRA files applied, of its text encoder and of
    /// its VAE to `nodes`, and answers with where each of the three comes out.
    fn load(&self, way: &Way, nodes: &mut Nodes) -> Result<(Value, Value, Value), String> {
        let (path, name) = &self.weights;
        let checkpoint = path.starts_with("checkpoints/");
        if checkpoint {
            nodes.add(
                "model",
                "CheckpointLoaderSimple",
                json!({"ckpt_name": name}),
            );
        } else if gguf(name) {
            nodes.add("model", "UnetLoaderGGUF", json!({"unet_name": name}));
        } else {
            nodes.add(
                "model",
                "UNETLoader",
                json!({"unet_name": name, "weight_dtype": "default"}),
            );
        }
        let text_encoder = match (&self.text_encoder, way.text_encoder) {
            (Some(name), Some(kind)) => {
                let loader = if gguf(name) {
                    "CLIPLoaderGGUF"
                } else {
                    "CLIPLoader"
                };
                nodes.add(
                    "text-encoder",
                    loader,
                    json!({"clip_name": name, "type": kind}),
                );
                link("text-encoder", 0)
            }
            (Some(_), None) => {
                return Err(
                    "its family takes the text encoders from the checkpoint, not a text encoder file"
                        .into(),
                );
            }
            (None, _) if checkpoint => link("model", 1),
            (None, _) => return Err("it loads no text encoder".into()),
        };
        let vae = match &self.vae {
            Some(name) => {
                nodes.add("vae", "VAELoader", json!({"vae_name": name}));
                link("vae", 0)
            }
            None if checkpoint => link("model", 2),
            None => return Err("it loads no VAE".into()),
        };
        let mut weights = link("model", 0);
        for (at, (name, strength)) in self.loras.iter().enumerate() {
            let id = format!("lora-{}", at + 1);
            nodes.add(
                &id,
                "LoraLoaderModelOnly",
                json!({"model": weights, "lora_name": name, "strength_model": strength}),
            );
            weights = link(&id, 0);
        }
        Ok((weights, text_encoder, vae))
    }
}

/// Adds the encoded prompts of `order` to `nodes`, as `positive` and `negative`.
fn encode(nodes: &mut Nodes, order: &Order, cfg: f64, text_encoder: &Value) {
    nodes.add(
        "positive",
        "CLIPTextEncode",
        json!({"text": order.positive, "clip": text_encoder}),
    );
    // without guidance the negative is not used: it is zeroed, as the workflows of such
    // models do, rather than encoded for nothing
    if (cfg - 1.0).abs() < f64::EPSILON {
        nodes.add(
            "negative",
            "ConditioningZeroOut",
            json!({"conditioning": link("positive", 0)}),
        );
    } else {
        nodes.add(
            "negative",
            "CLIPTextEncode",
            json!({"text": order.negative, "clip": text_encoder}),
        );
    }
}

/// Whether the file of `name` is a GGUF, which loaders of their own load.
fn gguf(name: &str) -> bool {
    std::path::Path::new(name)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("gguf"))
}

/// How many of `steps` the share `cut` of them is, rounded, and at least one.
fn share(cut: f64, steps: u32) -> u32 {
    let wanted = cut * f64::from(steps);
    (1..=steps)
        .find(|&n| f64::from(n) + 0.5 > wanted)
        .unwrap_or(steps)
}

/// An output of the node `id`, as an input of another links to it.
fn link(id: &str, output: u32) -> Value {
    json!([id, output])
}

/// The nodes of a graph, by their ids.
#[derive(Default)]
struct Nodes(Map<String, Value>);

impl Nodes {
    fn add(&mut self, id: &str, class_type: &str, inputs: Value) {
        let mut node = Map::new();
        node.insert("class_type".to_owned(), class_type.into());
        node.insert("inputs".to_owned(), inputs);
        self.0.insert(id.to_owned(), Value::Object(node));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fmt::Write;

    const SUM: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    /// A catalog of a model of each family, of made-up files.
    fn catalog() -> Catalog {
        let file = |role: &str| {
            format!("{{url: https://example.com/f, sha256: {SUM}, size: 1, role: {role}}}")
        };
        image_desk_catalog::parse(&format!(
            "\
files:
  checkpoints/sample-xl.safetensors: {model}
  vae_approx/taesdxl_encoder.pth: {taesd}
  vae_approx/taesdxl_decoder.pth: {taesd}
  diffusion_models/sample-anima.safetensors: {model}
  text_encoders/sample-small-te.safetensors: {te}
  vae/sample-wan-vae.safetensors: {vae}
  vae_approx/lighttaew2_1.safetensors: {taesd}
  diffusion_models/sample-krea-Q8_0.gguf: {model}
  text_encoders/sample-vl-te-Q8_0.gguf: {te}
  diffusion_models/sample-moss.safetensors: {model}
  text_encoders/sample-large-te.safetensors: {te}
  vae/sample-flux2-vae.safetensors: {vae}
  loras/Sample/style.safetensors: {lora}
  loras/Sample/speed.safetensors: {lora}
  diffusion_models/sample-h3.safetensors: {model}
  text_encoders/sample-vl-big.safetensors: {te}
  vae/sample-h3-vae.safetensors: {vae}
  diffusion_models/sample-p.safetensors: {model}
  text_encoders/sample-p-te.safetensors: {te}
  vae/sample-p-vae.safetensors: {vae}
  diffusion_models/sample-qwen.safetensors: {model}
  loras/Sample/turbo.safetensors: {lora}
  text_encoders/sample-vl-small.safetensors: {te}
  vae/sample-qwen-vae.safetensors: {vae}
models:
  - id: sample-xl
    family: sdxl
    name: Sample XL
    files:
      - path: checkpoints/sample-xl.safetensors
      - {{path: vae_approx/taesdxl_encoder.pth, optional: true}}
      - {{path: vae_approx/taesdxl_decoder.pth, optional: true}}
    recommended: {{width: 1024, height: 1344, steps: 30, cfg: 6.0, sampler: euler_ancestral, scheduler: normal}}
    gacha: {{cut: 0.3}}
  - id: sample-anima
    family: anima
    name: Sample Anima
    files:
      - path: diffusion_models/sample-anima.safetensors
      - path: text_encoders/sample-small-te.safetensors
      - path: vae/sample-wan-vae.safetensors
      - {{path: vae_approx/lighttaew2_1.safetensors, optional: true}}
    recommended: {{width: 1024, height: 1024, steps: 30, cfg: 4.5, sampler: er_sde, scheduler: simple}}
    gacha: {{cut: 0.25}}
  - id: sample-krea
    family: krea2
    name: Sample Krea
    files:
      - path: diffusion_models/sample-krea-Q8_0.gguf
      - path: text_encoders/sample-vl-te-Q8_0.gguf
      - path: vae/sample-wan-vae.safetensors
      - {{path: vae_approx/lighttaew2_1.safetensors, optional: true}}
    recommended: {{width: 1024, height: 1024, steps: 8, cfg: 1.0, sampler: euler, scheduler: simple}}
    gacha: {{cut: 0.375}}
  - id: sample-moss
    family: moss-image
    name: Sample MOSS
    files:
      - path: diffusion_models/sample-moss.safetensors
      - {{path: loras/Sample/style.safetensors, strength: 0.8}}
      - {{path: loras/Sample/speed.safetensors, optional: true}}
      - path: text_encoders/sample-large-te.safetensors
      - path: vae/sample-flux2-vae.safetensors
    recommended: {{width: 1024, height: 1024, steps: 25, cfg: 2.5, sampler: er_sde, scheduler: simple}}
    gacha: {{cut: 0.3}}
{edits}",
            model = file("model"),
            te = file("text_encoder"),
            vae = file("vae"),
            lora = file("lora"),
            taesd = file("taesd"),
            edits = EDIT_MODELS,
        ))
        .expect("the catalog of the tests is whole")
    }

    /// The models of the catalog of the tests that edit pictures.
    const EDIT_MODELS: &str = "  - id: sample-h3
    family: minimax-h3-image
    name: Sample H3
    files:
      - path: diffusion_models/sample-h3.safetensors
      - path: text_encoders/sample-vl-big.safetensors
      - path: vae/sample-h3-vae.safetensors
    recommended: {width: 2048, height: 2048, steps: 6, cfg: 1.0, sampler: euler, scheduler: simple}
  - id: sample-p
    family: p-h3-image
    name: Sample P
    files:
      - path: diffusion_models/sample-p.safetensors
      - path: text_encoders/sample-p-te.safetensors
      - path: vae/sample-p-vae.safetensors
    sigmas: [1.0, 0.5, 0]
    recommended: {width: 2048, height: 2048, steps: 2, cfg: 1.0, sampler: euler, scheduler: simple}
  - id: sample-qwen
    family: qwen-image-2.1
    name: Sample Qwen
    files:
      - path: diffusion_models/sample-qwen.safetensors
      - {path: loras/Sample/turbo.safetensors, strength: 0.9}
      - path: text_encoders/sample-vl-small.safetensors
      - path: vae/sample-qwen-vae.safetensors
    recommended: {width: 1024, height: 1024, steps: 30, cfg: 4.0, sampler: euler, scheduler: simple}
  - id: sample-qwen-turbo
    family: qwen-image-2.1
    name: Sample Qwen Turbo
    files:
      - path: diffusion_models/sample-qwen.safetensors
      - path: text_encoders/sample-vl-small.safetensors
      - path: vae/sample-qwen-vae.safetensors
    sigmas: [1.0, 0.8, 0.4, 0]
    recommended: {width: 1024, height: 1024, steps: 3, cfg: 1.0, sampler: euler, scheduler: simple}
";

    /// Lists every file of the catalog by its path inside its folder, as ComfyUI on Linux
    /// does, and a pair of tiny autoencoder files by the name they share.
    fn everything(path: &str) -> Option<String> {
        crate::comfyui::lister(path).map(|(_, name)| name)
    }

    /// Lists every file but those of `paths`.
    fn all_but(paths: &'static [&'static str]) -> impl Fn(&str) -> Option<String> {
        move |path| (!paths.contains(&path)).then(|| everything(path)).flatten()
    }

    const POSITIVE: &str = "a girl standing in a field of flowers, blue sky";
    const NEGATIVE: &str = "blurry";
    const SEED: u64 = 1_234_567_890_123;

    /// The pictures of the edits of the tests, as `LoadImage` loads them.
    const PICTURES: [&str; 2] = ["image-desk/aa.png", "image-desk/bb.png"];

    /// The graph of an edit by `id` of `pictures`, at 1024x1344, with the user's `loras`.
    fn edited(id: &str, pictures: &[&str], loras: &[(String, f64)]) -> Value {
        let catalog = catalog();
        let model = catalog.model(id).expect("the model is in the catalog");
        let settings = Settings {
            width: 1024,
            height: 1344,
            ..model.recommended.clone()
        };
        let order = Order {
            positive: "make <Picture 1> a night scene",
            negative: "",
            seed: SEED,
            settings: &settings,
            gacha: None,
            loras,
            controlnets: &[],
            edit_options: EditOptions::default(),
        };
        let pictures: Vec<String> = pictures.iter().map(|&name| name.to_owned()).collect();
        let graph = edit(&catalog, model, &order, &pictures, &everything)
            .unwrap_or_else(|error| panic!("{id}: {error}"));
        whole(&graph);
        graph
    }

    /// Asserts that every link of `graph` leads to a node of it.
    fn whole(graph: &Value) {
        for (id, node) in graph.as_object().expect("a graph is an object") {
            for (input, value) in node["inputs"].as_object().into_iter().flatten() {
                if let (Some(from), Some(_)) = (value[0].as_str(), value[1].as_u64()) {
                    assert!(
                        graph[from].is_object(),
                        "{id}.{input} leads to no node {from}"
                    );
                }
            }
        }
    }

    /// The pictures an input of the node of `id` takes, as they are loaded: each `LoadImage`,
    /// through the nodes between, by the name it loads.
    fn loaded(graph: &Value, id: &str) -> Vec<(String, Vec<String>)> {
        (1..)
            .map_while(|n| {
                let input = format!("images.image_{n}");
                graph[id]["inputs"].get(&input)?;
                let (mut at, _) = source(graph, id, &input);
                let mut between = Vec::new();
                while class(graph, at) != "LoadImage" {
                    between.push(class(graph, at));
                    at = source(graph, at, "input").0;
                }
                let name = node(graph, at)["inputs"]["image"].as_str()?.to_owned();
                Some((name, between))
            })
            .collect()
    }

    #[test]
    fn an_edit_of_h3_image_takes_its_pictures_on_the_grid_and_samples_its_steps() {
        let graph = edited("sample-h3", &PICTURES, &[]);
        let (sample, slot) = sampled(&graph);
        assert_eq!(slot, 0);
        let (condition, latent) = source(&graph, sample, "latent_image");
        assert_eq!(
            (class(&graph, condition), latent),
            ("MiniMaxH3ImageConditioning".to_owned(), 1)
        );
        let inputs = &node(&graph, condition)["inputs"];
        assert_eq!(
            (&inputs["prompt"], &inputs["width"], &inputs["height"]),
            (
                &json!("make <Picture 1> a night scene"),
                &json!(1024),
                &json!(1344)
            )
        );
        let fitted = vec!["ResizeImageMaskNode".to_owned()];
        assert_eq!(
            loaded(&graph, condition),
            [
                ("image-desk/aa.png".to_owned(), fitted.clone()),
                ("image-desk/bb.png".to_owned(), fitted)
            ]
        );
        let (fit, _) = source(&graph, condition, "images.image_1");
        assert_eq!(
            (
                &node(&graph, fit)["inputs"]["resize_type"],
                &node(&graph, fit)["inputs"]["resize_type.multiple"]
            ),
            (&json!("scale to multiple"), &json!(32))
        );
        let (encoder, _) = source(&graph, condition, "clip");
        assert_eq!(node(&graph, encoder)["inputs"]["type"], "minimax");
        assert_eq!(
            class(&graph, source(&graph, condition, "vae").0),
            "VAELoader"
        );
        let (guider, _) = source(&graph, sample, "guider");
        assert_eq!(source(&graph, guider, "positive"), (condition, 0));
        let (negative, _) = source(&graph, guider, "negative");
        assert_eq!(class(&graph, negative), "ConditioningZeroOut");
        assert_eq!(
            class(&graph, source(&graph, guider, "model").0),
            "UNETLoader"
        );
        let (sigmas, _) = source(&graph, sample, "sigmas");
        assert_eq!(
            (
                class(&graph, sigmas),
                &node(&graph, sigmas)["inputs"]["steps"]
            ),
            ("BasicScheduler".to_owned(), &json!(6))
        );
        assert_eq!(
            node(&graph, source(&graph, sample, "noise").0)["inputs"]["noise_seed"],
            SEED
        );
        // from the words alone
        let graph = edited("sample-h3", &[], &[]);
        let (condition, _) = source(&graph, sampled(&graph).0, "latent_image");
        assert!(loaded(&graph, condition).is_empty());
    }

    #[test]
    fn an_edit_of_p_h3_image_samples_its_sigmas_on_the_model_shifted_as_its_makers_say() {
        let graph = edited("sample-p", &PICTURES, &[]);
        let (sample, _) = sampled(&graph);
        let (condition, _) = source(&graph, sample, "latent_image");
        assert_eq!(class(&graph, condition), "PH3ImageConditioning");
        assert_eq!(
            loaded(&graph, condition),
            [
                ("image-desk/aa.png".to_owned(), Vec::new()),
                ("image-desk/bb.png".to_owned(), Vec::new())
            ]
        );
        let (sigmas, _) = source(&graph, sample, "sigmas");
        assert_eq!(
            node(&graph, sigmas),
            &json!({"class_type": "ManualSigmas", "inputs": {"sigmas": "1, 0.5, 0"}})
        );
        let (guider, _) = source(&graph, sample, "guider");
        let (shift, _) = source(&graph, guider, "model");
        assert_eq!(
            (
                class(&graph, shift),
                &node(&graph, shift)["inputs"]["shift_video"],
                &node(&graph, shift)["inputs"]["shift_audio"]
            ),
            ("MiniMaxH3SigmaShift".to_owned(), &json!(1.0), &json!(1.0))
        );
        let user = [("image-desk/civitai-1.safetensors".to_owned(), 0.5)];
        let graph = edited("sample-p", &PICTURES, &user);
        let (guider, _) = source(&graph, sampled(&graph).0, "guider");
        let (shift, _) = source(&graph, guider, "model");
        let (lora, _) = source(&graph, shift, "model");
        assert_eq!(
            (
                class(&graph, lora),
                &node(&graph, lora)["inputs"]["lora_name"]
            ),
            (
                "LoraLoaderModelOnly".to_owned(),
                &json!("image-desk/civitai-1.safetensors")
            )
        );
    }

    #[test]
    fn an_edit_of_qwen_image_is_led_by_its_prompt_at_the_resolution_of_its_size() {
        let user = [("image-desk/civitai-1.safetensors".to_owned(), 0.5)];
        let graph = edited("sample-qwen", &PICTURES, &user);
        let (split, _) = source(&graph, PICTURE, "images");
        assert_eq!(
            class(&graph, split),
            "SplitImageWithAlpha",
            "a picture without alpha"
        );
        let (decode, _) = source(&graph, split, "image");
        let (sample, _) = source(&graph, decode, "samples");
        let (text, latent) = source(&graph, sample, "latent_image");
        assert_eq!(
            (class(&graph, text), latent),
            ("TextEncodeQwenImage21".to_owned(), 2)
        );
        let inputs = &node(&graph, text)["inputs"];
        assert_eq!(
            (
                &inputs["prompt"],
                &inputs["negative_prompt"],
                &inputs["resolution"]
            ),
            (
                &json!("make <Picture 1> a night scene"),
                &json!(" "),
                &json!(1173)
            ),
            "a space where the guidance is not 1, the side of a square of the area"
        );
        assert_eq!(loaded(&graph, text).len(), 2);
        assert_eq!(
            node(&graph, source(&graph, text, "clip").0)["inputs"]["type"],
            "qwen_image"
        );
        let (guider, _) = source(&graph, sample, "guider");
        assert_eq!(
            (
                source(&graph, guider, "positive"),
                source(&graph, guider, "negative"),
                &node(&graph, guider)["inputs"]["cfg"]
            ),
            ((text, 0), (text, 1), &json!(4.0))
        );
        // the model: its LoRAs, the catalog's then the user's, then its cache
        let (cache, _) = source(&graph, guider, "model");
        assert_eq!(class(&graph, cache), "QwenImage21Cache");
        let (user_lora, _) = source(&graph, cache, "model");
        let (catalog_lora, _) = source(&graph, user_lora, "model");
        assert_eq!(
            (
                &node(&graph, user_lora)["inputs"]["lora_name"],
                &node(&graph, catalog_lora)["inputs"]["lora_name"]
            ),
            (
                &json!("image-desk/civitai-1.safetensors"),
                &json!("Sample/turbo.safetensors")
            )
        );
        let (sigmas, _) = source(&graph, sample, "sigmas");
        assert_eq!(source(&graph, sigmas, "model"), (cache, 0));
    }

    #[test]
    fn an_edit_of_qwen_image_from_words_alone_is_of_the_size_of_its_order() {
        // along its sigmas, unguided
        let graph = edited("sample-qwen-turbo", &[], &[]);
        let (split, _) = source(&graph, PICTURE, "images");
        let (sample, _) = source(&graph, source(&graph, split, "image").0, "samples");
        let (latent, _) = source(&graph, sample, "latent_image");
        assert_eq!(
            node(&graph, latent),
            &json!({"class_type": "EmptyLatentImage", "inputs": {"width": 1024, "height": 1344, "batch_size": 1}})
        );
        let (guider, _) = source(&graph, sample, "guider");
        let (text, _) = source(&graph, guider, "positive");
        assert_eq!(node(&graph, text)["inputs"]["negative_prompt"], "");
        assert!(node(&graph, text)["inputs"].get("vae").is_none());
        assert_eq!(
            class(&graph, source(&graph, sample, "sigmas").0),
            "ManualSigmas"
        );
    }

    /// A catalog of a tool of each kind, of made-up files, in subfolders as ComfyUI lists them.
    fn tools() -> Catalog {
        image_desk_catalog::parse(&format!(
            "\
files:
  diffusion_models/sr/sample-sr.safetensors: {{url: https://example.com/f, sha256: {SUM}, size: 1, role: model}}
  vae/sample-ae.safetensors: {{url: https://example.com/f, sha256: {SUM}, size: 1, role: vae}}
  ben3/sample-ben3.pth: {{url: https://example.com/f, sha256: {SUM}, size: 1, role: model}}
tools:
  - id: sr
    kind: kandinsky-imagesr
    name: SR
    files: [{{path: diffusion_models/sr/sample-sr.safetensors}}, {{path: vae/sample-ae.safetensors}}]
  - id: ben3
    kind: ben3
    name: BEN3
    files: [{{path: ben3/sample-ben3.pth}}]
"
        ))
        .unwrap()
    }

    #[test]
    fn an_upscale_makes_the_picture_twice_as_large_with_kandinsky_imagesr() {
        let catalog = tools();
        let sr = catalog.tool("sr").unwrap();
        let graph = tool(&catalog, sr, "image-desk/aa.png", &everything).unwrap();
        whole(&graph);
        let (upscale, slot) = source(&graph, PICTURE, "images");
        assert_eq!(class(&graph, PICTURE), "PreviewImage");
        assert_eq!(
            (class(&graph, upscale).as_str(), slot),
            ("KandinskySRUpscale", 0)
        );
        let inputs = &node(&graph, upscale)["inputs"];
        // the settings of the reference: twice, its middle creativity, a quarter of overlap
        for (input, value) in [
            ("upscale_factor", json!("2")),
            ("creativity", json!(4)),
            ("overlap", json!(0.25)),
            ("tile_batch_size", json!(1)),
        ] {
            assert_eq!(inputs[input], value, "{input}");
        }
        let (image, _) = source(&graph, upscale, "image");
        assert_eq!(
            node(&graph, image),
            &json!({"class_type": "LoadImage", "inputs": {"image": "image-desk/aa.png"}})
        );
        let (model, _) = source(&graph, upscale, "sr_model");
        assert_eq!(
            node(&graph, model),
            &json!({"class_type": "KandinskySRModelLoader", "inputs": {"model_name": "sr/sample-sr.safetensors", "weight_dtype": "default"}})
        );
        let (vae, _) = source(&graph, upscale, "vae");
        assert_eq!(
            node(&graph, vae),
            &json!({"class_type": "VAELoader", "inputs": {"vae_name": "sample-ae.safetensors"}})
        );
    }

    #[test]
    fn a_cutout_takes_the_background_out_with_ben3_leaving_it_transparent() {
        let catalog = tools();
        let ben3 = catalog.tool("ben3").unwrap();
        let graph = tool(&catalog, ben3, "image-desk/aa.png", &everything).unwrap();
        whole(&graph);
        let (cutout, slot) = source(&graph, PICTURE, "images");
        assert_eq!(
            (class(&graph, cutout).as_str(), slot),
            ("BEN3RemoveBackground", 0),
            "its picture, not its mask"
        );
        let inputs = &node(&graph, cutout)["inputs"];
        for (input, value) in [
            ("model_name", json!("sample-ben3.pth")),
            ("background", json!("transparent")),
            ("batch_size", json!(1)),
            ("precision", json!("fp16")),
        ] {
            assert_eq!(inputs[input], value, "{input}");
        }
        let (image, _) = source(&graph, cutout, "image");
        assert_eq!(node(&graph, image)["inputs"]["image"], "image-desk/aa.png");
    }

    #[test]
    fn tool_with_applies_cutout_background_and_upscale_scale_and_creativity() {
        let catalog = tools();
        let sr = catalog.tool("sr").unwrap();
        let up_opts = crate::orders::ToolOptions {
            background: None,
            scale: Some(4),
            creativity: Some(7),
        };
        let g_up = tool_with(&catalog, sr, "image-desk/aa.png", &up_opts, &everything).unwrap();
        let (upscale, _) = source(&g_up, PICTURE, "images");
        assert_eq!(node(&g_up, upscale)["inputs"]["upscale_factor"], json!("4"));
        assert_eq!(node(&g_up, upscale)["inputs"]["creativity"], json!(7));

        let ben3 = catalog.tool("ben3").unwrap();
        let cut_opts = crate::orders::ToolOptions {
            background: Some(crate::orders::CutoutBackground::White),
            scale: None,
            creativity: None,
        };
        let g_cut = tool_with(&catalog, ben3, "image-desk/aa.png", &cut_opts, &everything).unwrap();
        let (cutout, _) = source(&g_cut, PICTURE, "images");
        assert_eq!(node(&g_cut, cutout)["inputs"]["background"], json!("white"));
    }

    #[test]
    fn turnaround_360_with_seed_sets_noise_seed() {
        let sum = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let cat = image_desk_catalog::parse(&format!(
            "\
files:
  diffusion_models/minimini-h3-fl2va-svdq-v1.0.safetensors: {{url: https://example.com/h3, sha256: {sum}, size: 1, role: model}}
  loras/minimax_h3_flf2v_lora_v1.safetensors: {{url: https://example.com/lora, sha256: {sum}, size: 1, role: lora}}
  text_encoders/qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors: {{url: https://example.com/clip, sha256: {sum}, size: 1, role: text_encoder}}
  vae/minimax_h3_video_vae_fp16.safetensors: {{url: https://example.com/vae, sha256: {sum}, size: 1, role: vae}}
tools:
  - id: turnaround
    kind: minimini-h3-turnaround
    name: MiniMini-H3 360
    files:
      - path: diffusion_models/minimini-h3-fl2va-svdq-v1.0.safetensors
      - path: loras/minimax_h3_flf2v_lora_v1.safetensors
      - path: text_encoders/qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors
      - path: vae/minimax_h3_video_vae_fp16.safetensors
"
        ))
        .expect("parse catalog");
        let ta = cat.tool("turnaround").unwrap();
        let g = turnaround_360_with_seed(
            &cat,
            ta,
            "image-desk/pic.png",
            12,
            None,
            123_456,
            &everything,
        )
        .unwrap();
        assert_eq!(g["noise"]["inputs"]["noise_seed"], json!(123_456));
    }

    #[test]
    fn a_tool_is_not_run_without_its_files() {
        let catalog = tools();
        for (id, path) in [
            ("sr", "vae/sample-ae.safetensors"),
            ("sr", "diffusion_models/sr/sample-sr.safetensors"),
            ("ben3", "ben3/sample-ben3.pth"),
        ] {
            let paths: &'static [&'static str] = Box::leak(Box::new([path]));
            let error = tool(
                &catalog,
                catalog.tool(id).unwrap(),
                "a.png",
                &all_but(paths),
            )
            .unwrap_err();
            assert!(error.contains(path), "{error}");
        }
    }

    #[test]
    fn an_inpaint_crops_what_the_mask_paints_draws_it_again_and_stitches_it_back() {
        let catalog = catalog();
        let model = catalog.model("sample-xl").unwrap();
        let settings = Settings {
            width: 832,
            height: 1216,
            ..model.recommended.clone()
        };
        let user = [("image-desk/civitai-1.safetensors".to_owned(), 0.5)];
        let order = Order {
            positive: "a smile",
            negative: "blurry",
            seed: SEED,
            settings: &settings,
            gacha: None,
            loras: &user,
            controlnets: &[],
            edit_options: EditOptions::default(),
        };
        let graph = inpaint(
            &catalog,
            model,
            &order,
            "image-desk/aa.png",
            "image-desk/mm.png",
            0.6,
            &everything,
        )
        .unwrap();
        whole(&graph);
        let (stitch, _) = source(&graph, PICTURE, "images");
        assert_eq!(class(&graph, stitch), "InpaintStitchImproved");
        let (crop, _) = source(&graph, stitch, "stitcher");
        assert_eq!(class(&graph, crop), "InpaintCropImproved");
        let (image, _) = source(&graph, crop, "image");
        assert_eq!(
            node(&graph, image),
            &json!({"class_type": "LoadImage", "inputs": {"image": "image-desk/aa.png"}})
        );
        let (mask, _) = source(&graph, crop, "mask");
        assert_eq!(
            node(&graph, mask),
            &json!({"class_type": "LoadImageMask", "inputs": {"image": "image-desk/mm.png", "channel": "red"}})
        );
        let cropped = &node(&graph, crop)["inputs"];
        // nothing outside the mask is changed: no blending, no holes filled, no growing
        for (input, value) in [
            ("mask_blend_pixels", json!(0)),
            ("mask_fill_holes", json!(false)),
            ("mask_expand_pixels", json!(0)),
            ("mask_invert", json!(false)),
            ("preresize", json!(false)),
            ("extend_for_outpainting", json!(false)),
            ("output_resize_to_target_size", json!(true)),
            ("output_target_width", json!(1024)),
            ("output_target_height", json!(1024)),
            ("context_from_mask_extend_factor", json!(2.0)),
            ("output_padding", json!("32")),
        ] {
            assert_eq!(cropped[input], value, "{input}");
        }
        let (decode, _) = source(&graph, stitch, "inpainted_image");
        let (sample, slot) = source(&graph, decode, "samples");
        assert_eq!(
            (class(&graph, sample), slot),
            ("SamplerCustomAdvanced".to_owned(), 0)
        );
        let (condition, latent) = source(&graph, sample, "latent_image");
        assert_eq!(
            (class(&graph, condition), latent),
            ("InpaintModelConditioning".to_owned(), 2)
        );
        assert_eq!(source(&graph, condition, "pixels"), (crop, 1));
        assert_eq!(source(&graph, condition, "mask"), (crop, 2));
        assert_eq!(node(&graph, condition)["inputs"]["noise_mask"], true);
        assert_eq!(source(&graph, condition, "vae"), ("model", 2));
        let (sigmas, _) = source(&graph, sample, "sigmas");
        assert_eq!(
            (
                &node(&graph, sigmas)["inputs"]["denoise"],
                &node(&graph, sigmas)["inputs"]["steps"]
            ),
            (&json!(0.6), &json!(30))
        );
        let (guider, _) = source(&graph, sample, "guider");
        assert_eq!(source(&graph, guider, "positive"), (condition, 0));
        assert_eq!(source(&graph, guider, "negative"), (condition, 1));
        let (differential, _) = source(&graph, guider, "model");
        assert_eq!(class(&graph, differential), "DifferentialDiffusion");
        assert_eq!(source(&graph, sigmas, "model"), (differential, 0));
        let (lora, _) = source(&graph, differential, "model");
        assert_eq!(class(&graph, lora), "LoraLoader");
        let (positive, _) = source(&graph, condition, "positive");
        assert_eq!(node(&graph, positive)["inputs"]["text"], "a smile");
        assert_eq!(source(&graph, positive, "clip"), (lora, 1));
    }

    #[test]
    fn an_inpaint_is_drawn_by_a_model_of_sdxl_alone() {
        let catalog = catalog();
        let model = catalog.model("sample-anima").unwrap();
        let settings = model.recommended.clone();
        let order = Order {
            positive: POSITIVE,
            negative: NEGATIVE,
            seed: SEED,
            settings: &settings,
            gacha: None,
            loras: &[],
            controlnets: &[],
            edit_options: EditOptions::default(),
        };
        let error =
            inpaint(&catalog, model, &order, "a.png", "m.png", 0.5, &everything).unwrap_err();
        assert!(error.contains("sdxl"), "{error}");
    }

    #[test]
    fn a_model_is_drawn_only_the_way_of_its_family() {
        let catalog = catalog();
        let (gacha_model, edit_model) = (
            catalog.model("sample-anima").unwrap(),
            catalog.model("sample-p").unwrap(),
        );
        let settings = gacha_model.recommended.clone();
        let order = Order {
            positive: POSITIVE,
            negative: NEGATIVE,
            seed: SEED,
            settings: &settings,
            gacha: gacha_model.gacha,
            loras: &[],
            controlnets: &[],
            edit_options: EditOptions::default(),
        };
        let error = graph(&catalog, edit_model, &order, Pass::Final, &everything).unwrap_err();
        assert!(error.contains("edits"), "{error}");
        let error = edit(&catalog, gacha_model, &order, &[], &everything).unwrap_err();
        assert!(error.contains("gacha"), "{error}");
    }

    /// The order of the tests for `model`: drawn as the catalog recommends, at 832x1216.
    fn order(model: &Model) -> (Settings, Option<Gacha>) {
        let settings = Settings {
            width: 832,
            height: 1216,
            ..model.recommended.clone()
        };
        (settings, model.gacha)
    }

    fn draw(id: &str, pass: Pass, listed: &dyn Fn(&str) -> Option<String>) -> Value {
        draw_with(id, pass, listed, &[])
    }

    /// The graph of `id` drawn with the user's `loras` as well.
    fn draw_with(
        id: &str,
        pass: Pass,
        listed: &dyn Fn(&str) -> Option<String>,
        loras: &[(String, f64)],
    ) -> Value {
        let catalog = catalog();
        let model = catalog.model(id).expect("the model is in the catalog");
        let (settings, gacha) = order(model);
        let order = Order {
            positive: POSITIVE,
            negative: NEGATIVE,
            seed: SEED,
            settings: &settings,
            gacha,
            loras,
            controlnets: &[],
            edit_options: EditOptions::default(),
        };
        graph(&catalog, model, &order, pass, listed)
            .unwrap_or_else(|error| panic!("{id} {pass:?}: {error}"))
    }

    #[test]
    fn the_users_loras_follow_those_of_the_catalog_on_the_model_alone_but_for_sdxl() {
        let user = [
            ("image-desk/civitai-1.safetensors".to_owned(), 0.6),
            ("image-desk/civitai-2.safetensors".to_owned(), -0.3),
        ];
        // what the guider draws with, from the last loader to the first
        let chain = |graph: &Value| {
            let (guider, _) = source(graph, sampled(graph).0, "guider");
            let mut model = source(graph, guider, "model").0.to_owned();
            let mut loras = Vec::new();
            while class(graph, &model).starts_with("LoraLoader") {
                let inputs = &node(graph, &model)["inputs"];
                loras.push((
                    class(graph, &model),
                    inputs["lora_name"].clone(),
                    inputs["strength_model"].clone(),
                    inputs["strength_clip"].clone(),
                ));
                model = source(graph, &model, "model").0.to_owned();
            }
            loras.reverse();
            loras
        };
        let only = |name: &str, strength: f64| {
            (
                "LoraLoaderModelOnly".to_owned(),
                json!(name),
                json!(strength),
                Value::Null,
            )
        };
        let graph = draw_with("sample-moss", Pass::Final, &everything, &user);
        assert_eq!(
            chain(&graph),
            [
                only("Sample/style.safetensors", 0.8),
                only("Sample/speed.safetensors", 1.0),
                only("image-desk/civitai-1.safetensors", 0.6),
                only("image-desk/civitai-2.safetensors", -0.3),
            ]
        );
        for id in ["sample-anima", "sample-krea"] {
            let graph = draw_with(id, Pass::Gacha, &everything, &user);
            assert!(
                chain(&graph)
                    .iter()
                    .all(|lora| lora.0 == "LoraLoaderModelOnly"),
                "{id}"
            );
            assert_eq!(chain(&graph).len(), 2, "{id}");
        }

        // SDXL: on the model and on the text encoder, which encodes the prompts
        let graph = draw_with("sample-xl", Pass::Gacha, &everything, &user);
        let both = |name: &str, strength: f64| {
            (
                "LoraLoader".to_owned(),
                json!(name),
                json!(strength),
                json!(strength),
            )
        };
        assert_eq!(
            chain(&graph),
            [
                both("image-desk/civitai-1.safetensors", 0.6),
                both("image-desk/civitai-2.safetensors", -0.3),
            ]
        );
        let (guider, _) = source(&graph, sampled(&graph).0, "guider");
        let (last, _) = source(&graph, guider, "model");
        for input in ["positive", "negative"] {
            let (encode, _) = source(&graph, guider, input);
            assert_eq!(source(&graph, encode, "clip"), (last, 1), "{input}");
        }
        let (first, _) = source(&graph, last, "model");
        assert_eq!(
            source(&graph, first, "clip").1,
            1,
            "the checkpoint's text encoder"
        );
        assert_eq!(
            class(&graph, source(&graph, first, "clip").0),
            "CheckpointLoaderSimple"
        );
        assert_eq!(
            chain(&draw_with("sample-xl", Pass::Final, &everything, &user)),
            chain(&graph),
            "a draft and its finished picture alike"
        );
    }

    /// The node of `id` in `graph`.
    fn node<'a>(graph: &'a Value, id: &str) -> &'a Value {
        let node = &graph[id];
        assert!(node.is_object(), "no node {id} in {graph:#}");
        node
    }

    /// The node an input of the node of `id` is linked to, and the output it takes.
    fn source<'a>(graph: &'a Value, id: &str, input: &str) -> (&'a str, u64) {
        let link = &node(graph, id)["inputs"][input];
        let (Some(from), Some(slot)) = (link[0].as_str(), link[1].as_u64()) else {
            panic!("{id}.{input} is no link: {link}");
        };
        node(graph, from);
        (from, slot)
    }

    fn class(graph: &Value, id: &str) -> String {
        node(graph, id)["class_type"]
            .as_str()
            .expect("a node has a class")
            .to_owned()
    }

    /// The decoding of the picture of `PICTURE`, a draft shrunk after it.
    fn decoded(graph: &Value) -> &str {
        assert_eq!(class(graph, PICTURE), "PreviewImage", "{graph:#}");
        let (mut decode, _) = source(graph, PICTURE, "images");
        if class(graph, decode) == "ImageScale" {
            decode = source(graph, decode, "image").0;
        }
        assert_eq!(class(graph, decode), "VAEDecode");
        decode
    }

    /// The node that makes the picture: the image of `PICTURE`, through its decoder.
    fn decoder(graph: &Value) -> (&str, u64) {
        source(graph, decoded(graph), "vae")
    }

    /// The sampler of the picture and the output of it that is decoded.
    fn sampled(graph: &Value) -> (&str, u64) {
        let decode = decoded(graph);
        let (sample, slot) = source(graph, decode, "samples");
        assert_eq!(class(graph, sample), "SamplerCustomAdvanced");
        (sample, slot)
    }

    /// The nodes `id` depends on, itself among them, with what each is.
    fn upstream(graph: &Value, id: &str) -> std::collections::BTreeMap<String, Value> {
        let mut found = std::collections::BTreeMap::new();
        let mut open = vec![id.to_owned()];
        while let Some(id) = open.pop() {
            let node = node(graph, &id).clone();
            for input in node["inputs"]
                .as_object()
                .into_iter()
                .flat_map(|i| i.values())
            {
                if let Some(from) = input[0].as_str()
                    && input[1].is_u64()
                {
                    open.push(from.to_owned());
                }
            }
            found.insert(id, node);
        }
        found
    }

    #[test]
    fn a_finished_picture_runs_the_whole_schedule_of_the_model_with_the_seed_of_the_order() {
        let graph = draw("sample-anima", Pass::Final, &everything);
        let (sample, slot) = sampled(&graph);
        assert_eq!(slot, 0, "the sampled latent, not an estimate");
        let (noise, _) = source(&graph, sample, "noise");
        assert_eq!(
            node(&graph, noise),
            &json!({"class_type": "RandomNoise", "inputs": {"noise_seed": 1_234_567_890_123_u64}})
        );
        let (sampler, _) = source(&graph, sample, "sampler");
        assert_eq!(
            node(&graph, sampler)["inputs"],
            json!({"sampler_name": "er_sde"})
        );
        let (sigmas, _) = source(&graph, sample, "sigmas");
        assert_eq!(class(&graph, sigmas), "BasicScheduler");
        let inputs = &node(&graph, sigmas)["inputs"];
        assert_eq!(
            (&inputs["scheduler"], &inputs["steps"], &inputs["denoise"]),
            (&json!("simple"), &json!(30), &json!(1.0))
        );
        let (guider, _) = source(&graph, sample, "guider");
        assert_eq!(class(&graph, guider), "CFGGuider");
        assert_eq!(node(&graph, guider)["inputs"]["cfg"], json!(4.5));
        let (latent, _) = source(&graph, sample, "latent_image");
        assert_eq!(
            node(&graph, latent),
            &json!({"class_type": "EmptyLatentImage", "inputs": {"width": 832, "height": 1216, "batch_size": 1}})
        );
    }

    #[test]
    fn the_prompts_are_encoded_by_the_text_encoder_of_the_model_for_its_family() {
        let graph = draw("sample-anima", Pass::Final, &everything);
        let (sample, _) = sampled(&graph);
        let (guider, _) = source(&graph, sample, "guider");
        for (input, text) in [("positive", POSITIVE), ("negative", NEGATIVE)] {
            let (encode, _) = source(&graph, guider, input);
            assert_eq!(class(&graph, encode), "CLIPTextEncode", "{input}");
            assert_eq!(
                node(&graph, encode)["inputs"]["text"],
                json!(text),
                "{input}"
            );
            let (clip, slot) = source(&graph, encode, "clip");
            assert_eq!(
                (node(&graph, clip), slot),
                (
                    &json!({"class_type": "CLIPLoader", "inputs": {"clip_name": "sample-small-te.safetensors", "type": "stable_diffusion"}}),
                    0
                ),
                "{input}"
            );
        }
        for (id, family_type) in [("sample-krea", "krea2"), ("sample-moss", "moss_image")] {
            let graph = draw(id, Pass::Final, &everything);
            let (guider, _) = source(&graph, sampled(&graph).0, "guider");
            let (encode, _) = source(&graph, guider, "positive");
            let (clip, _) = source(&graph, encode, "clip");
            assert_eq!(
                node(&graph, clip)["inputs"]["type"],
                json!(family_type),
                "{id}"
            );
        }
    }

    #[test]
    fn a_model_drawn_without_guidance_takes_no_negative_prompt() {
        // at a cfg of 1 the negative is not used; it is zeroed as the workflows of the model do
        let graph = draw("sample-krea", Pass::Final, &everything);
        let (guider, _) = source(&graph, sampled(&graph).0, "guider");
        assert_eq!(node(&graph, guider)["inputs"]["cfg"], json!(1.0));
        let (negative, _) = source(&graph, guider, "negative");
        assert_eq!(class(&graph, negative), "ConditioningZeroOut");
        let (positive, _) = source(&graph, guider, "positive");
        assert_eq!(source(&graph, negative, "conditioning"), (positive, 0));
        assert!(
            !graph.to_string().contains(NEGATIVE),
            "the negative is nowhere: {graph:#}"
        );
    }

    #[test]
    fn a_checkpoint_is_loaded_whole_and_gives_the_text_encoder_and_the_vae() {
        let graph = draw("sample-xl", Pass::Final, &everything);
        let (sample, _) = sampled(&graph);
        let (guider, _) = source(&graph, sample, "guider");
        let (model, slot) = source(&graph, guider, "model");
        assert_eq!(
            (node(&graph, model), slot),
            (
                &json!({"class_type": "CheckpointLoaderSimple", "inputs": {"ckpt_name": "sample-xl.safetensors"}}),
                0
            )
        );
        let (encode, _) = source(&graph, guider, "negative");
        assert_eq!(class(&graph, encode), "CLIPTextEncode");
        assert_eq!(source(&graph, encode, "clip"), (model, 1));
        assert_eq!(decoder(&graph), (model, 2));
        let (sigmas, _) = source(&graph, sample, "sigmas");
        assert_eq!(source(&graph, sigmas, "model"), (model, 0));
    }

    #[test]
    fn a_diffusion_model_is_loaded_by_the_loader_of_its_kind_of_file() {
        let graph = draw("sample-anima", Pass::Final, &everything);
        let (guider, _) = source(&graph, sampled(&graph).0, "guider");
        let (model, _) = source(&graph, guider, "model");
        assert_eq!(
            node(&graph, model),
            &json!({"class_type": "UNETLoader", "inputs": {"unet_name": "sample-anima.safetensors", "weight_dtype": "default"}})
        );
        let (vae, slot) = decoder(&graph);
        assert_eq!(
            (node(&graph, vae), slot),
            (
                &json!({"class_type": "VAELoader", "inputs": {"vae_name": "sample-wan-vae.safetensors"}}),
                0
            )
        );

        let graph = draw("sample-krea", Pass::Final, &everything);
        let (guider, _) = source(&graph, sampled(&graph).0, "guider");
        let (model, _) = source(&graph, guider, "model");
        assert_eq!(
            node(&graph, model),
            &json!({"class_type": "UnetLoaderGGUF", "inputs": {"unet_name": "sample-krea-Q8_0.gguf"}})
        );
        let (encode, _) = source(&graph, guider, "positive");
        let (clip, _) = source(&graph, encode, "clip");
        assert_eq!(
            node(&graph, clip),
            &json!({"class_type": "CLIPLoaderGGUF", "inputs": {"clip_name": "sample-vl-te-Q8_0.gguf", "type": "krea2"}})
        );
    }

    #[test]
    fn each_family_starts_from_its_own_empty_latent() {
        for (id, latent) in [
            ("sample-xl", "EmptyLatentImage"),
            ("sample-anima", "EmptyLatentImage"),
            ("sample-krea", "EmptyLatentImage"),
            ("sample-moss", "EmptyFlux2LatentImage"),
        ] {
            let graph = draw(id, Pass::Final, &everything);
            let (empty, _) = source(&graph, sampled(&graph).0, "latent_image");
            assert_eq!(class(&graph, empty), latent, "{id}");
        }
    }

    #[test]
    fn the_loras_are_applied_in_their_order_at_their_strength_and_an_optional_one_when_there() {
        let chain = |graph: &Value| {
            let (guider, _) = source(graph, sampled(graph).0, "guider");
            let mut model = source(graph, guider, "model").0.to_owned();
            let mut loras = Vec::new();
            while class(graph, &model) == "LoraLoaderModelOnly" {
                let inputs = &node(graph, &model)["inputs"];
                loras.push((
                    inputs["lora_name"].clone(),
                    inputs["strength_model"].clone(),
                ));
                model = source(graph, &model, "model").0.to_owned();
            }
            loras.reverse();
            (loras, class(graph, &model))
        };
        let graph = draw("sample-moss", Pass::Final, &everything);
        assert_eq!(
            chain(&graph),
            (
                vec![
                    (json!("Sample/style.safetensors"), json!(0.8)),
                    (json!("Sample/speed.safetensors"), json!(1.0)),
                ],
                "UNETLoader".to_owned()
            )
        );
        // the scheduler is of the model the loras were applied to
        let (sample, _) = sampled(&graph);
        let (sigmas, _) = source(&graph, sample, "sigmas");
        let (guider, _) = source(&graph, sample, "guider");
        assert_eq!(
            source(&graph, sigmas, "model"),
            source(&graph, guider, "model")
        );

        let without = all_but(&["loras/Sample/speed.safetensors"]);
        let graph = draw("sample-moss", Pass::Final, &without);
        assert_eq!(
            chain(&graph).0,
            [(json!("Sample/style.safetensors"), json!(0.8))]
        );
    }

    #[test]
    fn files_are_named_as_comfyui_lists_them() {
        // ComfyUI on Windows lists the files of a subfolder with backslashes
        let windows = |path: &str| everything(path).map(|name| name.replace('/', "\\"));
        let graph = draw("sample-moss", Pass::Final, &windows);
        assert!(
            graph.to_string().contains(r#""Sample\\style.safetensors""#),
            "{graph:#}"
        );
    }

    #[test]
    fn a_draft_is_the_estimate_of_the_finished_picture_at_the_cut_of_its_schedule() {
        let graph = draw(
            "sample-anima",
            Pass::Gacha,
            &all_but(&["vae_approx/lighttaew2_1.safetensors"]),
        );
        let (sample, slot) = sampled(&graph);
        assert_eq!(slot, 1, "the denoised estimate");
        let (split, high) = source(&graph, sample, "sigmas");
        assert_eq!(high, 0, "the first part of the schedule");
        assert_eq!(class(&graph, split), "SplitSigmas");
        // a quarter of 30 steps, rounded
        assert_eq!(node(&graph, split)["inputs"]["step"], json!(8));
        let (sigmas, _) = source(&graph, split, "sigmas");
        assert_eq!(node(&graph, sigmas)["inputs"]["steps"], json!(30));

        let graph = draw("sample-xl", Pass::Gacha, &everything);
        let (split, _) = source(&graph, sampled(&graph).0, "sigmas");
        assert_eq!(node(&graph, split)["inputs"]["step"], json!(9), "0.3 of 30");
    }

    #[test]
    fn a_draft_samples_from_the_same_noise_prompt_and_schedule_as_the_finished_picture() {
        for id in ["sample-xl", "sample-anima", "sample-krea", "sample-moss"] {
            let draft = draw(id, Pass::Gacha, &everything);
            let finished = draw(id, Pass::Final, &everything);
            let (sample, _) = sampled(&finished);
            for input in ["noise", "guider", "sampler", "latent_image"] {
                let (from, _) = source(&finished, sample, input);
                let (draft_from, _) = source(&draft, sampled(&draft).0, input);
                assert_eq!(
                    upstream(&draft, draft_from),
                    upstream(&finished, from),
                    "{id}: {input}"
                );
            }
            let (sigmas, _) = source(&finished, sample, "sigmas");
            let (split, _) = source(&draft, sampled(&draft).0, "sigmas");
            let (draft_sigmas, _) = source(&draft, split, "sigmas");
            assert_eq!(
                upstream(&draft, draft_sigmas),
                upstream(&finished, sigmas),
                "{id}: the schedule"
            );
        }
    }

    #[test]
    fn a_draft_of_a_distilled_model_is_cut_from_its_few_steps_as_well() {
        let graph = draw("sample-krea", Pass::Gacha, &everything);
        let (sample, slot) = sampled(&graph);
        assert_eq!(slot, 1, "the denoised estimate");
        let (split, _) = source(&graph, sample, "sigmas");
        assert_eq!(
            node(&graph, split)["inputs"]["step"],
            json!(3),
            "0.375 of 8"
        );
        let (sigmas, _) = source(&graph, split, "sigmas");
        assert_eq!(node(&graph, sigmas)["inputs"]["steps"], json!(8));
    }

    #[test]
    fn the_order_is_drawn_with_its_own_settings_whatever_the_catalog_recommends_now() {
        let catalog = catalog();
        let model = catalog.model("sample-anima").unwrap();
        let settings = Settings {
            width: 640,
            height: 960,
            steps: 12,
            cfg: 3.5,
            sampler: "euler".into(),
            scheduler: "beta".into(),
        };
        let order = Order {
            positive: POSITIVE,
            negative: NEGATIVE,
            seed: 7,
            settings: &settings,
            gacha: Some(Gacha { cut: 0.5 }),
            loras: &[],
            controlnets: &[],
            edit_options: EditOptions::default(),
        };
        let finished = graph(&catalog, model, &order, Pass::Final, &everything).unwrap();
        let (sample, _) = sampled(&finished);
        let (sigmas, _) = source(&finished, sample, "sigmas");
        let inputs = &node(&finished, sigmas)["inputs"];
        assert_eq!(
            (&inputs["scheduler"], &inputs["steps"]),
            (&json!("beta"), &json!(12))
        );
        let (guider, _) = source(&finished, sample, "guider");
        assert_eq!(node(&finished, guider)["inputs"]["cfg"], json!(3.5));
        let (sampler, _) = source(&finished, sample, "sampler");
        assert_eq!(
            node(&finished, sampler)["inputs"]["sampler_name"],
            json!("euler")
        );
        let (latent, _) = source(&finished, sample, "latent_image");
        assert_eq!(
            (
                &node(&finished, latent)["inputs"]["width"],
                &node(&finished, latent)["inputs"]["height"]
            ),
            (&json!(640), &json!(960))
        );
        let draft = graph(&catalog, model, &order, Pass::Gacha, &everything).unwrap();
        let (split, _) = source(&draft, sampled(&draft).0, "sigmas");
        assert_eq!(
            node(&draft, split)["inputs"]["step"],
            json!(6),
            "half of 12"
        );
    }

    #[test]
    fn a_draft_is_shrunk_to_its_long_side_before_it_is_shown_and_a_finished_picture_is_not() {
        let draft = draw("sample-anima", Pass::Gacha, &everything);
        let (shrink, _) = source(&draft, PICTURE, "images");
        assert_eq!(class(&draft, shrink), "ImageScale");
        let inputs = &node(&draft, shrink)["inputs"];
        // 832x1216 to a small picture: a long side of 384, the shape kept
        assert_eq!(
            (&inputs["width"], &inputs["height"]),
            (&json!(263), &json!(384))
        );
        assert_eq!(
            (&inputs["upscale_method"], &inputs["crop"]),
            (&json!("area"), &json!("disabled"))
        );
        let finished = draw("sample-anima", Pass::Final, &everything);
        let (shown, _) = source(&finished, PICTURE, "images");
        assert_eq!(class(&finished, shown), "VAEDecode", "at its own size");
    }

    #[test]
    fn a_draft_is_decoded_by_the_tiny_autoencoder_of_the_family_when_comfyui_has_it() {
        for (id, tiny) in [
            ("sample-xl", "taesdxl"),
            ("sample-anima", "lighttaew2_1.safetensors"),
            ("sample-krea", "lighttaew2_1.safetensors"),
        ] {
            let graph = draw(id, Pass::Gacha, &everything);
            let (vae, slot) = decoder(&graph);
            assert_eq!(
                (node(&graph, vae), slot),
                (
                    &json!({"class_type": "VAELoader", "inputs": {"vae_name": tiny}}),
                    0
                ),
                "{id}"
            );
            // the finished picture is decoded by the VAE of the model all the same
            let finished = draw(id, Pass::Final, &everything);
            let (vae, _) = decoder(&finished);
            assert!(!finished.to_string().contains(tiny), "{id}: {finished:#}");
            assert!(
                matches!(
                    class(&finished, vae).as_str(),
                    "VAELoader" | "CheckpointLoaderSimple"
                ),
                "{id}"
            );
        }
        // without it, by the VAE of the model
        let graph = draw(
            "sample-xl",
            Pass::Gacha,
            &all_but(&[
                "vae_approx/taesdxl_encoder.pth",
                "vae_approx/taesdxl_decoder.pth",
            ]),
        );
        assert_eq!(class(&graph, decoder(&graph).0), "CheckpointLoaderSimple");
        let graph = draw("sample-moss", Pass::Gacha, &everything);
        assert_eq!(
            node(&graph, decoder(&graph).0)["inputs"]["vae_name"],
            json!("sample-flux2-vae.safetensors")
        );
    }

    #[test]
    fn a_model_is_not_drawn_without_a_file_it_cannot_do_without() {
        let catalog = catalog();
        for (id, path) in [
            ("sample-anima", "diffusion_models/sample-anima.safetensors"),
            ("sample-anima", "text_encoders/sample-small-te.safetensors"),
            ("sample-anima", "vae/sample-wan-vae.safetensors"),
            ("sample-moss", "loras/Sample/style.safetensors"),
            ("sample-xl", "checkpoints/sample-xl.safetensors"),
        ] {
            let model = catalog.model(id).unwrap();
            let listed = |p: &str| (p != path).then(|| everything(p)).flatten();
            let (settings, gacha) = order(model);
            let order = Order {
                positive: POSITIVE,
                negative: NEGATIVE,
                seed: SEED,
                settings: &settings,
                gacha,
                loras: &[],
                controlnets: &[],
                edit_options: EditOptions::default(),
            };
            let error = graph(&catalog, model, &order, Pass::Final, &listed)
                .expect_err(&format!("{id} without {path}"));
            assert!(error.contains(path), "{error}");
        }
    }

    #[test]
    fn a_model_whose_files_its_family_cannot_load_is_refused() {
        let file = |role: &str| {
            format!("{{url: https://example.com/f, sha256: {SUM}, size: 1, role: {role}}}")
        };
        for (family, files, told) in [
            // an SDXL model takes its text encoders from its checkpoint
            (
                "sdxl",
                "[diffusion_models/m.safetensors, vae/v.safetensors]",
                "text encoder",
            ),
            (
                "sdxl",
                "[checkpoints/c.safetensors, text_encoders/t.safetensors]",
                "text encoder",
            ),
            (
                "anima",
                "[diffusion_models/m.safetensors, vae/v.safetensors]",
                "text encoder",
            ),
            (
                "krea2",
                "[diffusion_models/m.safetensors, text_encoders/t.safetensors]",
                "VAE",
            ),
            (
                "anima",
                "[diffusion_models/m.safetensors, text_encoders/t.safetensors, text_encoders/u.safetensors, vae/v.safetensors]",
                "text encoder",
            ),
        ] {
            let files: Vec<&str> = files.trim_matches(['[', ']']).split(", ").collect();
            let mut text = String::from("files:\n");
            for path in &files {
                let role = match path.split('/').next() {
                    Some("checkpoints" | "diffusion_models") => "model",
                    Some("text_encoders") => "text_encoder",
                    _ => "vae",
                };
                writeln!(text, "  {path}: {}", file(role)).unwrap();
            }
            write!(
                text,
                "models:\n  - id: m\n    family: {family}\n    name: M\n    files: [{}]\n    recommended: {{width: 1024, height: 1024, steps: 8, cfg: 1, sampler: euler, scheduler: simple}}\n    gacha: {{cut: 0.3}}\n",
                files.iter().map(|path| format!("{{path: {path}}}")).collect::<Vec<_>>().join(", ")
            )
            .unwrap();
            let catalog = image_desk_catalog::parse(&text).expect(&text);
            let (settings, gacha) = order(&catalog.models[0]);
            let order = Order {
                positive: POSITIVE,
                negative: NEGATIVE,
                seed: SEED,
                settings: &settings,
                gacha,
                loras: &[],
                controlnets: &[],
                edit_options: EditOptions::default(),
            };
            let error = graph(
                &catalog,
                &catalog.models[0],
                &order,
                Pass::Final,
                &everything,
            )
            .expect_err(&text);
            assert!(error.contains(told), "{family} {files:?}: {error}");
        }
    }

    #[test]
    fn every_model_of_the_sample_catalog_can_be_drawn_each_way_of_its_family() {
        let catalog = catalog();
        for model in &catalog.models {
            let (settings, gacha) = order(model);
            let order = Order {
                positive: POSITIVE,
                negative: NEGATIVE,
                seed: SEED,
                settings: &settings,
                gacha,
                loras: &[],
                controlnets: &[],
                edit_options: EditOptions::default(),
            };
            if model.family.edits() {
                for pictures in [Vec::new(), vec!["image-desk/aa.png".to_owned()]] {
                    let graph = edit(&catalog, model, &order, &pictures, &everything)
                        .unwrap_or_else(|error| panic!("{} {pictures:?}: {error}", model.id));
                    whole(&graph);
                }
                continue;
            }
            for pass in [Pass::Gacha, Pass::Final] {
                let graph = graph(&catalog, model, &order, pass, &everything)
                    .unwrap_or_else(|error| panic!("{} {pass:?}: {error}", model.id));
                decoder(&graph);
            }
        }
    }

    #[test]
    fn img2img_wires_vae_encode_optional_resize_denoise_loras_and_gacha_pass() {
        let catalog = catalog();
        let sdxl = catalog
            .models
            .iter()
            .find(|model| model.family == Family::Sdxl)
            .expect("sdxl model in sample catalog");
        let (settings, gacha) = order(sdxl);
        let loras = vec![("image-desk/style.safetensors".to_owned(), 0.7)];
        let ord = Order {
            positive: POSITIVE,
            negative: NEGATIVE,
            seed: SEED,
            settings: &settings,
            gacha,
            loras: &loras,
            controlnets: &[],
            edit_options: EditOptions::default(),
        };

        // Same size omits resize node; Final pass uses full sigmas and sample output 0.
        let same = img2img(
            &catalog,
            sdxl,
            &ord,
            Img2Img {
                picture: "image-desk/src.png",
                source_size: (settings.width, settings.height),
                denoise: 0.6,
            },
            Pass::Final,
            &everything,
        )
        .unwrap();
        assert!(same.get("resize").is_none());
        assert_eq!(same["picture-1"]["class_type"], "LoadImage");
        assert_eq!(same["encode"]["class_type"], "VAEEncode");
        assert_eq!(same["encode"]["inputs"]["pixels"], json!(["picture-1", 0]));
        assert_eq!(same["sigmas"]["inputs"]["denoise"], json!(0.6));
        assert_eq!(same["user-lora-1"]["class_type"], "LoraLoader");
        assert_eq!(
            same["sample"]["inputs"]["latent_image"],
            json!(["encode", 0])
        );
        assert_eq!(same["sample"]["inputs"]["sigmas"], json!(["sigmas", 0]));
        assert_eq!(same["decode"]["inputs"]["samples"], json!(["sample", 0]));

        // Different size inserts lanczos ImageScale before VAEEncode.
        let resized = img2img(
            &catalog,
            sdxl,
            &ord,
            Img2Img {
                picture: "image-desk/src.png",
                source_size: (512, 512),
                denoise: 0.45,
            },
            Pass::Final,
            &everything,
        )
        .unwrap();
        assert_eq!(resized["resize"]["class_type"], "ImageScale");
        assert_eq!(resized["resize"]["inputs"]["upscale_method"], "lanczos");
        assert_eq!(resized["encode"]["inputs"]["pixels"], json!(["resize", 0]));

        // Gacha pass inserts SplitSigmas and decodes denoised_output (index 1).
        let draft = img2img(
            &catalog,
            sdxl,
            &ord,
            Img2Img {
                picture: "image-desk/src.png",
                source_size: (settings.width, settings.height),
                denoise: 0.6,
            },
            Pass::Gacha,
            &everything,
        )
        .unwrap();
        assert_eq!(draft["cut"]["class_type"], "SplitSigmas");
        assert_eq!(draft["sample"]["inputs"]["sigmas"], json!(["cut", 0]));
        assert_eq!(draft["decode"]["inputs"]["samples"], json!(["sample", 1]));

        // Non-SDXL model is refused.
        let anima = catalog
            .models
            .iter()
            .find(|model| model.family == Family::Anima)
            .expect("anima model in sample catalog");
        assert!(
            img2img(
                &catalog,
                anima,
                &ord,
                Img2Img {
                    picture: "image-desk/src.png",
                    source_size: (512, 512),
                    denoise: 0.6,
                },
                Pass::Final,
                &everything,
            )
            .is_err()
        );
    }

    fn assert_stacked_controlnets(built: &Value) {
        // Slot 1: Union type -> SetUnionControlNetType inserted
        assert_eq!(built["cn-load-1"]["class_type"], "ControlNetLoader");
        assert_eq!(
            built["cn-load-1"]["inputs"]["control_net_name"],
            "union-promax.safetensors"
        );
        assert_eq!(built["cn-type-1"]["class_type"], "SetUnionControlNetType");
        assert_eq!(
            built["cn-type-1"]["inputs"]["control_net"],
            json!(["cn-load-1", 0])
        );
        assert_eq!(built["cn-type-1"]["inputs"]["type"], "openpose");
        assert_eq!(built["cn-img-1"]["class_type"], "LoadImage");
        assert_eq!(built["cn-img-1"]["inputs"]["image"], "image-desk/pose.png");
        assert_eq!(built["cn-apply-1"]["class_type"], "ControlNetApplyAdvanced");
        assert_eq!(
            built["cn-apply-1"]["inputs"]["positive"],
            json!(["positive", 0])
        );
        assert_eq!(
            built["cn-apply-1"]["inputs"]["negative"],
            json!(["negative", 0])
        );
        assert_eq!(
            built["cn-apply-1"]["inputs"]["control_net"],
            json!(["cn-type-1", 0])
        );
        assert_eq!(
            built["cn-apply-1"]["inputs"]["image"],
            json!(["cn-img-1", 0])
        );
        assert_eq!(built["cn-apply-1"]["inputs"]["strength"], 0.9);
        assert_eq!(built["cn-apply-1"]["inputs"]["start_percent"], 0.0);
        assert_eq!(built["cn-apply-1"]["inputs"]["end_percent"], 0.8);

        // Slot 2: Single type -> no cn-type-2, wired directly to cn-load-2 and chained from cn-apply-1
        assert!(built.get("cn-type-2").is_none());
        assert_eq!(built["cn-load-2"]["class_type"], "ControlNetLoader");
        assert_eq!(
            built["cn-apply-2"]["inputs"]["positive"],
            json!(["cn-apply-1", 0])
        );
        assert_eq!(
            built["cn-apply-2"]["inputs"]["negative"],
            json!(["cn-apply-1", 1])
        );
        assert_eq!(
            built["cn-apply-2"]["inputs"]["control_net"],
            json!(["cn-load-2", 0])
        );
        assert_eq!(built["cn-apply-2"]["inputs"]["strength"], 0.65);

        // Guider receives final chained conditioning
        assert_eq!(
            built["guider"]["inputs"]["positive"],
            json!(["cn-apply-2", 0])
        );
        assert_eq!(
            built["guider"]["inputs"]["negative"],
            json!(["cn-apply-2", 1])
        );
    }

    #[test]
    fn controlnet_union_single_and_stacked_wiring_for_gacha_final_and_img2img() {
        let catalog = catalog();
        let sdxl = catalog
            .models
            .iter()
            .find(|model| model.family == Family::Sdxl)
            .expect("sdxl model in sample catalog");
        let settings = sdxl.recommended.clone();
        let gacha_cfg = sdxl.gacha;
        let controls = [
            ControlInput {
                file: "union-promax.safetensors".into(),
                union_type: Some("openpose"),
                image_name: "image-desk/pose.png".into(),
                strength: 0.9,
                start_percent: 0.0,
                end_percent: 0.8,
            },
            ControlInput {
                file: "noobai-depth.safetensors".into(),
                union_type: None,
                image_name: "image-desk/depth.png".into(),
                strength: 0.65,
                start_percent: 0.05,
                end_percent: 0.75,
            },
        ];
        let ord = Order {
            positive: POSITIVE,
            negative: NEGATIVE,
            seed: SEED,
            settings: &settings,
            gacha: gacha_cfg,
            loras: &[],
            controlnets: &controls,
            edit_options: EditOptions::default(),
        };

        for pass in [Pass::Gacha, Pass::Final] {
            let built = graph(&catalog, sdxl, &ord, pass, &everything).unwrap();
            assert_stacked_controlnets(&built);
        }

        let i2i = img2img(
            &catalog,
            sdxl,
            &ord,
            Img2Img {
                picture: "image-desk/src.png",
                source_size: (settings.width, settings.height),
                denoise: 0.6,
            },
            Pass::Final,
            &everything,
        )
        .unwrap();
        assert_stacked_controlnets(&i2i);
    }

    #[test]
    fn controlnet_all_seven_union_types() {
        use image_desk_catalog::ControlNetType;

        let catalog = catalog();
        let sdxl = catalog
            .models
            .iter()
            .find(|model| model.family == Family::Sdxl)
            .expect("sdxl model in sample catalog");
        let settings = sdxl.recommended.clone();

        // All 7 union modes emit exact ComfyUI UNION_CONTROLNET_TYPES strings.
        let expected_types = [
            (ControlNetType::Openpose, "openpose"),
            (ControlNetType::Depth, "depth"),
            (ControlNetType::Normal, "normal"),
            (ControlNetType::Canny, "canny/lineart/anime_lineart/mlsd"),
            (ControlNetType::Lineart, "canny/lineart/anime_lineart/mlsd"),
            (ControlNetType::Tile, "tile"),
            (ControlNetType::Softedge, "hed/pidi/scribble/ted"),
        ];
        for (mode, expected) in expected_types {
            let controls = [ControlInput {
                file: "union-promax.safetensors".into(),
                union_type: Some(mode.union_name()),
                image_name: "image-desk/ctrl.png".into(),
                strength: 0.8,
                start_percent: 0.0,
                end_percent: 0.8,
            }];
            let ord = Order {
                positive: POSITIVE,
                negative: NEGATIVE,
                seed: SEED,
                settings: &settings,
                gacha: sdxl.gacha,
                loras: &[],
                controlnets: &controls,
                edit_options: EditOptions::default(),
            };
            let built = graph(&catalog, sdxl, &ord, Pass::Final, &everything).unwrap();
            assert_eq!(built["cn-type-1"]["inputs"]["type"], expected, "{mode:?}");
        }
    }

    #[test]
    fn controlnet_shares_loader_for_same_file() {
        use image_desk_catalog::ControlNetType;

        let catalog = catalog();
        let sdxl = catalog
            .models
            .iter()
            .find(|model| model.family == Family::Sdxl)
            .expect("sdxl model in sample catalog");
        let settings = sdxl.recommended.clone();
        let mk =
            |file: &str, union_type: Option<&'static str>, img: &str, strength: f64| ControlInput {
                file: file.into(),
                union_type,
                image_name: img.into(),
                strength,
                start_percent: 0.0,
                end_percent: 0.8,
            };
        let shared_controls = [
            mk(
                "union-promax.safetensors",
                Some(ControlNetType::Openpose.union_name()),
                "image-desk/pose.png",
                0.9,
            ),
            mk(
                "union-promax.safetensors",
                Some(ControlNetType::Depth.union_name()),
                "image-desk/depth.png",
                0.65,
            ),
            mk(
                "union-promax.safetensors",
                Some(ControlNetType::Normal.union_name()),
                "image-desk/normal.png",
                0.75,
            ),
            mk(
                "noobai-depth.safetensors",
                None,
                "image-desk/extra.png",
                0.5,
            ),
        ];
        let ord = Order {
            positive: POSITIVE,
            negative: NEGATIVE,
            seed: SEED,
            settings: &settings,
            gacha: sdxl.gacha,
            loras: &[],
            controlnets: &shared_controls,
            edit_options: EditOptions::default(),
        };
        let i2i_src = Img2Img {
            picture: "image-desk/src.png",
            source_size: (settings.width, settings.height),
            denoise: 0.6,
        };
        for built in [
            graph(&catalog, sdxl, &ord, Pass::Gacha, &everything).unwrap(),
            graph(&catalog, sdxl, &ord, Pass::Final, &everything).unwrap(),
            img2img(&catalog, sdxl, &ord, i2i_src, Pass::Final, &everything).unwrap(),
        ] {
            let loaders = built
                .as_object()
                .unwrap()
                .values()
                .filter(|node| node["class_type"] == "ControlNetLoader")
                .count();
            assert_eq!(loaders, 2, "two distinct ControlNet files -> two loaders");
            assert!(built.get("cn-load-1").is_some());
            assert!(built.get("cn-load-2").is_none(), "slot 2 shares cn-load-1");
            assert!(built.get("cn-load-3").is_none(), "slot 3 shares cn-load-1");
            assert!(
                built.get("cn-load-4").is_some(),
                "distinct file gets cn-load-4"
            );
            for n in 1..=3 {
                assert_eq!(
                    built[format!("cn-type-{n}")]["inputs"]["control_net"],
                    json!(["cn-load-1", 0])
                );
            }
            assert_eq!(built["cn-type-3"]["inputs"]["type"], "normal");
            assert_eq!(
                built["cn-apply-4"]["inputs"]["control_net"],
                json!(["cn-load-4", 0])
            );
        }
    }

    #[test]
    fn sam3d_turnaround_and_vggt_graphs_wire_nodes_and_validate_inputs() {
        let sum = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let cat = image_desk_catalog::parse(&format!(
            "\
files:
  detection/sam_3d_body_dinov3_bf16.safetensors: {{url: https://example.com/sam3d, sha256: {sum}, size: 1, role: model}}
  diffusion_models/minimini-h3-fl2va-svdq-v1.0.safetensors: {{url: https://example.com/h3, sha256: {sum}, size: 1, role: model}}
  loras/minimax_h3_flf2v_lora_v1.safetensors: {{url: https://example.com/lora, sha256: {sum}, size: 1, role: lora}}
  text_encoders/qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors: {{url: https://example.com/clip, sha256: {sum}, size: 1, role: text_encoder}}
  vae/minimax_h3_video_vae_fp16.safetensors: {{url: https://example.com/vae, sha256: {sum}, size: 1, role: vae}}
  vggt/vggt-1b.safetensors: {{url: https://example.com/vggt, sha256: {sum}, size: 1, role: model}}
  ben3/ben3.pth: {{url: https://example.com/ben3, sha256: {sum}, size: 1, role: model}}
tools:
  - id: sam3d
    kind: sam-3d-body
    name: SAM 3D Body
    files: [{{path: detection/sam_3d_body_dinov3_bf16.safetensors}}]
  - id: turnaround
    kind: minimini-h3-turnaround
    name: MiniMini-H3 360
    files:
      - path: diffusion_models/minimini-h3-fl2va-svdq-v1.0.safetensors
      - path: loras/minimax_h3_flf2v_lora_v1.safetensors
      - path: text_encoders/qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors
      - path: vae/minimax_h3_video_vae_fp16.safetensors
  - id: vggt
    kind: vggt-geometry
    name: VGGT
    files: [{{path: vggt/vggt-1b.safetensors}}]
  - id: ben3
    kind: ben3
    name: BEN3
    files: [{{path: ben3/ben3.pth}}]
"
        ))
        .expect("parse catalog");

        let sam = cat.tool("sam3d").unwrap();
        let g_sam = sam3d_body(&cat, sam, "image-desk/pic.png", &everything).unwrap();
        assert_eq!(g_sam["model"]["class_type"], "SAM3DBody_Loader");
        assert_eq!(
            g_sam["model"]["inputs"]["model_file"],
            "sam_3d_body_dinov3_bf16.safetensors"
        );
        assert_eq!(g_sam["predict"]["class_type"], "SAM3DBody_Predict");
        assert_eq!(g_sam["predict"]["inputs"]["image"], json!(["load", 0]));
        assert_eq!(
            g_sam["predict"]["inputs"]["sam3d_body_model"],
            json!(["model", 0])
        );
        assert_eq!(g_sam["pose-file"]["class_type"], "BuildPoseFile");
        assert_eq!(g_sam["pose-file"]["inputs"]["format"], "glb");
        assert_eq!(
            g_sam["pose-file"]["inputs"]["format.mesh_style"],
            "openpose"
        );
        assert_eq!(g_sam["save-pose"]["class_type"], "SaveGLB");
        assert_eq!(g_sam["render"]["class_type"], "SAM3DBody_Render");
        assert_eq!(g_sam["render"]["inputs"]["render_style"], "openpose_2d");
        assert_eq!(g_sam[PICTURE]["class_type"], "PreviewImage");

        let ta = cat.tool("turnaround").unwrap();
        let ben3 = cat.tool("ben3").unwrap();
        let g_ta =
            turnaround_360(&cat, ta, "image-desk/pic.png", 12, Some(ben3), &everything).unwrap();
        assert_eq!(g_ta["cutout"]["class_type"], "BEN3RemoveBackground");
        assert_eq!(g_ta["unet"]["class_type"], "OrbitX2VLoadH3UNET");
        assert_eq!(g_ta["lora"]["class_type"], "LoraLoaderModelOnly");
        assert_eq!(g_ta["clip"]["inputs"]["type"], "minimax");
        assert_eq!(g_ta["condition"]["class_type"], "MiniMaxH3ImageToVideo");
        assert_eq!(
            g_ta["condition"]["inputs"]["first_frame"],
            json!(["cutout", 0])
        );
        assert_eq!(
            g_ta["condition"]["inputs"]["last_frame"],
            json!(["cutout", 0])
        );
        assert_eq!(g_ta["condition"]["inputs"]["length"], 73);
        assert_eq!(g_ta["video"]["class_type"], "SaveVideo");
        assert_eq!(g_ta["video"]["inputs"]["format"], "mp4");
        assert_eq!(g_ta[PICTURE]["class_type"], "PreviewImage");
        assert!(turnaround_360(&cat, ta, "image-desk/pic.png", 4, None, &everything).is_err());

        let vg = cat.tool("vggt").unwrap();
        let frames = vec![
            "image-desk/f0.png".to_owned(),
            "image-desk/f1.png".to_owned(),
            "image-desk/f2.png".to_owned(),
        ];
        let g_vg = vggt_estimate(&cat, vg, &frames, &everything).unwrap();
        assert_eq!(g_vg["vggt"]["class_type"], "VideoPoseEstimator");
        assert_eq!(g_vg["vggt"]["inputs"]["frames"], json!(["batch-3", 0]));
        assert_eq!(g_vg["vggt"]["inputs"]["resolution"], 518);
        assert!(vggt_estimate(&cat, vg, &[], &everything).is_err());
    }

    fn mesh_and_rig_test_catalog() -> Catalog {
        let sum = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        image_desk_catalog::parse(&format!(
            "\
files:
  diffusion_models/trellis_2_int8_convrot.safetensors: {{url: https://example.com/t2, sha256: {sum}, size: 1, role: model}}
  clip_vision/dino_v3_L_naf_fp32.safetensors: {{url: https://example.com/dino, sha256: {sum}, size: 1, role: clip_vision}}
  vae/trellis_2_shape_vae_bf16.safetensors: {{url: https://example.com/t2shape, sha256: {sum}, size: 1, role: vae}}
  vae/trellis_2_texture_vae_bf16.safetensors: {{url: https://example.com/t2tex, sha256: {sum}, size: 1, role: vae}}
  checkpoints/hunyuan3d-dit-v2-mv-turbo_fp16.safetensors: {{url: https://example.com/hy, sha256: {sum}, size: 1, role: model}}
  unirig/skeleton.safetensors: {{url: https://example.com/ur-skel, sha256: {sum}, size: 1, role: model}}
  unirig/skin.safetensors: {{url: https://example.com/ur-skin, sha256: {sum}, size: 1, role: model}}
  make_it_animatable/mia.safetensors: {{url: https://example.com/mia, sha256: {sum}, size: 1, role: model}}
  ben3/ben3.pth: {{url: https://example.com/ben3, sha256: {sum}, size: 1, role: model}}
tools:
  - id: trellis2
    kind: trellis2
    name: TRELLIS.2
    files:
      - path: diffusion_models/trellis_2_int8_convrot.safetensors
      - path: clip_vision/dino_v3_L_naf_fp32.safetensors
      - path: vae/trellis_2_shape_vae_bf16.safetensors
      - path: vae/trellis_2_texture_vae_bf16.safetensors
  - id: hunyuan3d
    kind: hunyuan3d
    name: Hunyuan3D
    files: [{{path: checkpoints/hunyuan3d-dit-v2-mv-turbo_fp16.safetensors}}]
  - id: unirig
    kind: unirig
    name: UniRig
    files: [{{path: unirig/skeleton.safetensors}}, {{path: unirig/skin.safetensors}}]
  - id: mia
    kind: make-it-animatable
    name: Make-It-Animatable
    files: [{{path: make_it_animatable/mia.safetensors}}]
  - id: ben3
    kind: ben3
    name: BEN3
    files: [{{path: ben3/ben3.pth}}]
"
        ))
        .expect("parse catalog")
    }

    #[test]
    fn mesh_3d_graphs_support_trellis2_and_hunyuan3d_core_nodes() {
        let cat = mesh_and_rig_test_catalog();
        let t2 = cat.tool("trellis2").unwrap();
        let ben3 = cat.tool("ben3").unwrap();
        let g_t2 = mesh_3d(
            &cat,
            t2,
            &["image-desk/single.png".to_owned()],
            None,
            Some(ben3),
            &everything,
        )
        .unwrap();
        assert_eq!(g_t2["cutout"]["class_type"], "BEN3RemoveBackground");
        assert_eq!(g_t2["crop"]["class_type"], "ImageCropToMask");
        assert_eq!(g_t2["model"]["class_type"], "UNETLoader");
        assert_eq!(g_t2["clip-vision"]["class_type"], "CLIPVisionLoader");
        assert_eq!(
            g_t2["shape-vae"]["inputs"]["vae_name"],
            "trellis_2_shape_vae_bf16.safetensors"
        );
        assert_eq!(
            g_t2["texture-vae"]["inputs"]["vae_name"],
            "trellis_2_texture_vae_bf16.safetensors"
        );
        assert_eq!(g_t2["cond"]["class_type"], "Trellis2Conditioning");
        assert_eq!(g_t2["cond"]["inputs"]["image"], json!(["crop", 0]));
        assert_eq!(
            g_t2["decode-struct"]["class_type"],
            "VaeDecodeStructureTrellis2"
        );
        assert_eq!(g_t2["decode-shape"]["class_type"], "VaeDecodeShapeTrellis");
        assert_eq!(g_t2["decode-tex"]["class_type"], "VaeDecodeTextureTrellis");
        assert_eq!(g_t2["smooth"]["class_type"], "MeshSmoothNormals");
        assert_eq!(g_t2["paint"]["class_type"], "PaintMesh");
        assert_eq!(g_t2["mesh"]["class_type"], "SaveGLB");

        let hy = cat.tool("hunyuan3d").unwrap();
        let mv = vec![
            "image-desk/f0.png".to_owned(),
            "image-desk/f1.png".to_owned(),
            "image-desk/f2.png".to_owned(),
            "image-desk/f3.png".to_owned(),
        ];
        let g_hy = mesh_3d(&cat, hy, &mv, None, None, &everything).unwrap();
        assert_eq!(g_hy["model"]["class_type"], "ImageOnlyCheckpointLoader");
        assert_eq!(g_hy["sampling"]["class_type"], "ModelSamplingAuraFlow");
        assert_eq!(
            g_hy["cond"]["class_type"],
            "Hunyuan3Dv2ConditioningMultiView"
        );
        assert_eq!(g_hy["cond"]["inputs"]["front"], json!(["encode-front", 0]));
        assert_eq!(g_hy["cond"]["inputs"]["left"], json!(["encode-left", 0]));
        assert_eq!(g_hy["cond"]["inputs"]["back"], json!(["encode-back", 0]));
        assert_eq!(g_hy["cond"]["inputs"]["right"], json!(["encode-right", 0]));
        assert_eq!(g_hy["guidance"]["class_type"], "FluxGuidance");
        assert_eq!(g_hy["latent"]["class_type"], "EmptyLatentHunyuan3Dv2");
        assert_eq!(g_hy["sample"]["class_type"], "KSampler");
        assert_eq!(g_hy["decode"]["class_type"], "VAEDecodeHunyuan3D");
        assert_eq!(g_hy["decode"]["inputs"]["vae"], json!(["model", 2]));
        assert_eq!(g_hy["voxel"]["class_type"], "VoxelToMesh");
        assert_eq!(g_hy["mesh"]["class_type"], "SaveGLB");

        let g_hy_single = mesh_3d(
            &cat,
            hy,
            &["image-desk/single.png".to_owned()],
            None,
            Some(ben3),
            &everything,
        )
        .unwrap();
        assert_eq!(g_hy_single["cond"]["class_type"], "Hunyuan3Dv2Conditioning");
        assert_eq!(
            g_hy_single["encode-1"]["inputs"]["image"],
            json!(["cutout", 0])
        );
    }

    #[test]
    fn rig_3d_graphs_support_unirig_and_mia_nodes() {
        let cat = mesh_and_rig_test_catalog();
        let ur = cat.tool("unirig").unwrap();
        let g_ur = rig_3d(&cat, ur, "3d/raw.glb", &everything).unwrap();
        assert_eq!(g_ur["load-mesh"]["class_type"], "UniRigLoadMesh");
        assert_eq!(g_ur["load-mesh"]["inputs"]["source_folder"], "input");
        assert_eq!(g_ur["load-mesh"]["inputs"]["file_path"], "3d/raw.glb");
        assert_eq!(g_ur["model"]["class_type"], "UniRigLoadModel");
        assert_eq!(g_ur["export"]["class_type"], "UniRigAutoRig");

        let mia = cat.tool("mia").unwrap();
        let g_mia = rig_3d(&cat, mia, "3d/raw.glb", &everything).unwrap();
        assert_eq!(g_mia["export"]["class_type"], "MakeItAnimatableRig");
        assert_eq!(g_mia["export"]["inputs"]["input_model_path"], "3d/raw.glb");
        assert!(rig_3d(&cat, mia, "", &everything).is_err());
    }

    fn ideogram46_catalog() -> Catalog {
        let file = |role: &str| {
            format!("{{url: https://example.com/f, sha256: {SUM}, size: 1, role: {role}}}")
        };
        image_desk_catalog::parse(&format!(
            "\
files:
  diffusion_models/ideogram-4.6-dev-INT8-ConvRot.safetensors: {model}
  text_encoders/qwen3vl_8b_int8_convrot.safetensors: {te}
  vae/flux2-vae.safetensors: {vae}
  loras/Ideogram-4.6/Realism_Engine_Ideogram_4_6_V1.safetensors: {lora}
  loras/Ideogram-4.6/ideogram_4_turbotime_v1.safetensors: {lora}
  loras/Ideogram-4.6/ideogram46_magic_prompt_bf16.safetensors: {lora}
models:
  - id: ideogram-4.6-realism-turbotime
    family: ideogram-4.6
    name: Ideogram 4.6 Realism TurboTime
    files:
      - path: diffusion_models/ideogram-4.6-dev-INT8-ConvRot.safetensors
      - path: text_encoders/qwen3vl_8b_int8_convrot.safetensors
      - path: vae/flux2-vae.safetensors
      - path: loras/Ideogram-4.6/Realism_Engine_Ideogram_4_6_V1.safetensors
        strength: 0.75
      - path: loras/Ideogram-4.6/ideogram_4_turbotime_v1.safetensors
        strength: 1.0
      - path: loras/Ideogram-4.6/ideogram46_magic_prompt_bf16.safetensors
        target: magic-prompt
        optional: true
    recommended: {{width: 1024, height: 1024, steps: 4, cfg: 1, sampler: euler, scheduler: simple}}
",
            model = file("model"),
            te = file("text_encoder"),
            vae = file("vae"),
            lora = file("lora"),
        ))
        .unwrap()
    }

    fn ideogram46_sample_graph() -> Value {
        let cat = ideogram46_catalog();
        let model = cat.model("ideogram-4.6-realism-turbotime").unwrap();
        let settings = Settings {
            width: 992,
            height: 1472,
            ..model.recommended.clone()
        };
        let order = Order {
            positive: "image 1の背景をimage 2の公園に変えて",
            negative: "",
            seed: SEED,
            settings: &settings,
            gacha: None,
            loras: &[],
            controlnets: &[],
            edit_options: EditOptions::default(),
        };
        let pics = vec![
            "image-desk/p1.png".to_owned(),
            "image-desk/p2.png".to_owned(),
        ];
        let g = edit(&cat, model, &order, &pics, &everything).unwrap();
        whole(&g);
        g
    }

    #[test]
    fn ideogram_46_edit_wires_diffusion_loras_and_magic_prompt() {
        let g = ideogram46_sample_graph();

        assert_eq!(g["model"]["class_type"], "UNETLoader");
        assert_eq!(g["text-encoder"]["class_type"], "CLIPLoader");
        assert_eq!(g["text-encoder"]["inputs"]["type"], "ideogram4");
        assert_eq!(g["vae"]["class_type"], "VAELoader");

        assert_eq!(g["lora-1"]["class_type"], "LoraLoaderModelOnly");
        assert_eq!(
            g["lora-1"]["inputs"]["lora_name"],
            "Ideogram-4.6/Realism_Engine_Ideogram_4_6_V1.safetensors"
        );
        assert_eq!(g["lora-1"]["inputs"]["strength_model"], 0.75);
        assert_eq!(g["lora-2"]["class_type"], "LoraLoaderModelOnly");
        assert_eq!(
            g["lora-2"]["inputs"]["lora_name"],
            "Ideogram-4.6/ideogram_4_turbotime_v1.safetensors"
        );
        assert_eq!(g["lora-2"]["inputs"]["strength_model"], 1.0);
        assert!(g.get("lora-3").is_none());
        assert_eq!(g["guider"]["class_type"], "BasicGuider");
        assert_eq!(g["guider"]["inputs"]["model"], json!(["lora-2", 0]));

        assert_eq!(g["magic-prompt-lora"]["class_type"], "LoraLoader");
        assert_eq!(g["magic-prompt-lora"]["inputs"]["strength_model"], 0.0);
        assert_eq!(g["magic-prompt-lora"]["inputs"]["strength_clip"], 1.0);
        assert_eq!(
            g["magic-prompt-lora"]["inputs"]["clip"],
            json!(["text-encoder", 0])
        );
        assert_eq!(g["magic-prompt"]["class_type"], "Ideogram46MagicPrompt");
        assert_eq!(
            g["magic-prompt"]["inputs"]["clip"],
            json!(["magic-prompt-lora", 1])
        );
        assert_eq!(
            g["magic-prompt"]["inputs"]["images.image1"],
            json!(["picture-1", 0])
        );
        assert_eq!(
            g["magic-prompt"]["inputs"]["images.image2"],
            json!(["picture-2", 0])
        );
        assert!(g["magic-prompt"]["inputs"].get("width").is_none());
        assert!(g["magic-prompt"]["inputs"].get("height").is_none());
        assert_eq!(g["positive"]["class_type"], "CLIPTextEncode");
        assert_eq!(
            g["positive"]["inputs"]["clip"],
            json!(["text-encoder", 0]),
            "CLIPTextEncode must receive the untouched base CLIP"
        );
        assert_eq!(g["positive"]["inputs"]["text"], json!(["magic-prompt", 0]));
    }

    #[test]
    fn ideogram_46_edit_wires_references_scheduler_and_snapback() {
        let g = ideogram46_sample_graph();

        for n in [1, 2] {
            let fit = &g[format!("fit-{n}")];
            assert_eq!(fit["class_type"], "ResizeImageMaskNode");
            assert_eq!(fit["inputs"]["resize_type"], "stretch to multiple");
            assert_eq!(fit["inputs"]["resize_type.multiple"], 32);
            assert_eq!(fit["inputs"]["scale_method"], "lanczos");
            assert_eq!(g[format!("encode-{n}")]["class_type"], "VAEEncode");
            assert_eq!(g[format!("ref-{n}")]["class_type"], "ReferenceLatent");
        }
        assert_eq!(g["ref-1"]["inputs"]["conditioning"], json!(["positive", 0]));
        assert_eq!(g["ref-2"]["inputs"]["conditioning"], json!(["ref-1", 0]));
        assert_eq!(g["guider"]["inputs"]["conditioning"], json!(["ref-2", 0]));

        assert_eq!(g["latent"]["class_type"], "EmptyFlux2LatentImage");
        assert_eq!(g["latent"]["inputs"]["width"], 992);
        assert_eq!(g["latent"]["inputs"]["height"], 1472);
        assert_eq!(g["sigmas"]["class_type"], "Ideogram4Scheduler");
        assert_eq!(g["sigmas"]["inputs"]["steps"], 4);
        assert_eq!(g["sigmas"]["inputs"]["mu"], 1.25);
        assert_eq!(g["sigmas"]["inputs"]["std"], 2.25);
        assert_eq!(g["sigmas"]["inputs"]["alpha"], 0.25);
        assert_eq!(g["snapback"]["class_type"], "Ideogram46Snapback");
        assert_eq!(g["snapback"]["inputs"]["image"], json!(["decode", 0]));
        assert_eq!(
            g["snapback"]["inputs"]["reference"],
            json!(["picture-1", 0])
        );
        assert_eq!(g["snapback"]["inputs"]["change_threshold"], 15.0);
        assert_eq!(g["snapback"]["inputs"]["blur"], 8.0);
        assert_eq!(g["snapback"]["inputs"]["feather"], 60.0);
        assert_eq!(g["snapback"]["inputs"]["shade_match"], true);
        assert_eq!(g[PICTURE]["inputs"]["images"], json!(["snapback", 0]));
    }

    #[test]
    fn ideogram_46_handles_zero_refs_json_direct_magic_off_missing_mp_lora_and_snapback_off() {
        let cat = ideogram46_catalog();
        let model = cat.model("ideogram-4.6-realism-turbotime").unwrap();
        let settings = model.recommended.clone();

        // 0 references: Magic Prompt receives width/height; no ReferenceLatent; no Snapback
        let t2i_order = Order {
            positive: "a red fox in snow",
            negative: "",
            seed: SEED,
            settings: &settings,
            gacha: None,
            loras: &[],
            controlnets: &[],
            edit_options: EditOptions::default(),
        };
        let t2i = edit(&cat, model, &t2i_order, &[], &everything).unwrap();
        whole(&t2i);
        assert_eq!(t2i["magic-prompt"]["inputs"]["width"], 1024);
        assert_eq!(t2i["magic-prompt"]["inputs"]["height"], 1024);
        assert!(t2i["magic-prompt"]["inputs"].get("images.image1").is_none());
        assert!(t2i.get("ref-1").is_none());
        assert!(t2i.get("snapback").is_none());
        assert_eq!(t2i[PICTURE]["inputs"]["images"], json!(["decode", 0]));

        // Structured JSON prompt bypasses Magic Prompt even when enabled
        let json_prompt =
            r#"{"instruction_caption":{"high_level_instruction":"change hat to red"}}"#;
        let json_order = Order {
            positive: json_prompt,
            ..t2i_order.clone()
        };
        let pics = vec!["image-desk/p1.png".to_owned()];
        let g_json = edit(&cat, model, &json_order, &pics, &everything).unwrap();
        whole(&g_json);
        assert!(g_json.get("magic-prompt-lora").is_none());
        assert!(g_json.get("magic-prompt").is_none());
        assert_eq!(g_json["positive"]["inputs"]["text"], json_prompt);
        assert!(g_json.get("snapback").is_some());

        // Magic Prompt OFF + Snapback OFF
        let off_order = Order {
            edit_options: EditOptions {
                magic_prompt: Some(false),
                snapback: Some(false),
            },
            ..t2i_order.clone()
        };
        let g_off = edit(&cat, model, &off_order, &pics, &everything).unwrap();
        whole(&g_off);
        assert!(g_off.get("magic-prompt-lora").is_none());
        assert!(g_off.get("magic-prompt").is_none());
        assert_eq!(g_off["positive"]["inputs"]["text"], "a red fox in snow");
        assert!(g_off.get("snapback").is_none());
        assert_eq!(g_off[PICTURE]["inputs"]["images"], json!(["decode", 0]));

        // Optional Magic Prompt LoRA not installed -> bypasses Magic Prompt cleanly
        let without_mp = all_but(&["loras/Ideogram-4.6/ideogram46_magic_prompt_bf16.safetensors"]);
        let g_no_mp = edit(&cat, model, &t2i_order, &pics, &without_mp).unwrap();
        whole(&g_no_mp);
        assert!(g_no_mp.get("magic-prompt-lora").is_none());
        assert!(g_no_mp.get("magic-prompt").is_none());
        assert_eq!(g_no_mp["positive"]["inputs"]["text"], "a red fox in snow");
    }
}
