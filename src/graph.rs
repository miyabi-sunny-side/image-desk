//! The graph `ComfyUI` draws a picture with, in the form of its API (`POST /prompt`). The
//! families of models differ in how they are loaded and in their empty latent; the sampling
//! is the same for all of them, so that a draft and the finished picture of one seed are the
//! same picture at two points of one schedule.
use image_desk_catalog::{Catalog, Family, Gacha, Model, Role, Settings};
use serde_json::{Map, Value, json};

use crate::picture;

/// What a picture is drawn from. Its settings are its own: those the catalog recommended when
/// it was asked for, which the catalog may since have changed.
#[derive(Debug, Clone, PartialEq)]
pub struct Order<'a> {
    pub positive: &'a str,
    pub negative: &'a str,
    pub seed: u64,
    /// The size, the steps, the guidance and the sampling of the finished picture.
    pub settings: &'a Settings,
    /// How much of the schedule of the finished picture a draft runs.
    pub gacha: Gacha,
    /// The user's LoRAs, each by its name as `ComfyUI` lists it and its strength, applied after
    /// those of the catalog.
    pub loras: &'a [(String, f64)],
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
    let files = Files::of(catalog, model, listed)?;
    let way = Way::of(model.family);
    let mut nodes = Nodes::default();

    let (mut weights, mut text_encoder, vae) = files.load(&way, &mut nodes)?;
    for (at, (name, strength)) in order.loras.iter().enumerate() {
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
    let settings = order.settings;
    encode(&mut nodes, order, settings.cfg, &text_encoder);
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
            "positive": link("positive", 0),
            "negative": link("negative", 0),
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
            let step = share(order.gacha.cut, settings.steps);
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
    /// The LoRA files, in their order, with their strengths.
    loras: Vec<(String, f64)>,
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
                Role::Lora => loras.push((name, used.strength.unwrap_or(1.0))),
                // the encoder and the decoder of a pair go by the name they share
                Role::Taesd => {
                    tiny.get_or_insert(name);
                }
            }
        }
        Ok(Self {
            weights: weights.ok_or("it loads no model file")?,
            text_encoder,
            vae,
            loras,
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
",
            model = file("model"),
            te = file("text_encoder"),
            vae = file("vae"),
            lora = file("lora"),
            taesd = file("taesd"),
        ))
        .expect("the catalog of the tests is whole")
    }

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

    /// The order of the tests for `model`: drawn as the catalog recommends, at 832x1216.
    fn order(model: &Model) -> (Settings, Gacha) {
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
            gacha: Gacha { cut: 0.5 },
            loras: &[],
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
    fn every_model_of_the_built_in_catalog_can_be_drawn_both_ways() {
        let catalog = image_desk_catalog::parse(crate::catalog::BUILT_IN).unwrap();
        for model in &catalog.models {
            let (settings, gacha) = order(model);
            let order = Order {
                positive: POSITIVE,
                negative: NEGATIVE,
                seed: SEED,
                settings: &settings,
                gacha,
                loras: &[],
            };
            for pass in [Pass::Gacha, Pass::Final] {
                let graph = graph(&catalog, model, &order, pass, &everything)
                    .unwrap_or_else(|error| panic!("{} {pass:?}: {error}", model.id));
                decoder(&graph);
            }
        }
    }
}
