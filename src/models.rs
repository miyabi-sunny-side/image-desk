//! The answer to `GET /api/models`: the models and the tools of the catalogs, each told whether
//! ComfyUI has the files (and a tool the nodes) it cannot do without.
use image_desk_catalog::{Catalog, ControlNetType, Family, Gacha, Operation, Settings, ToolKind};
use serde::Serialize;

use crate::comfyui::{Ideogram46Support, Installed};

#[derive(Debug, Serialize)]
pub struct Answer<'a> {
    /// Why ComfyUI could not tell which files it has, when it could not. No model can be
    /// drawn with then.
    pub comfyui_error: Option<&'a str>,
    /// Whether ComfyUI has the nodes an inpaint is drawn with.
    pub inpaint: bool,
    /// Every model of the catalogs, in their order, those that cannot be drawn with included.
    pub models: Vec<Listed<'a>>,
    /// Every tool of the catalogs, in their order, those that cannot be run included.
    pub tools: Vec<ListedTool<'a>>,
    /// Every `ControlNet` of the catalogs, in their order, those not installed included.
    pub controlnets: Vec<ListedControlNet<'a>>,
}

#[derive(Debug, Serialize)]
pub struct ListedControlNet<'a> {
    pub id: &'a str,
    pub family: Family,
    pub name: &'a str,
    /// `"union"` or `"single"`.
    pub kind: &'static str,
    pub types: Vec<ControlNetType>,
    /// Whether ComfyUI has its `ControlNet` model file.
    pub available: bool,
    /// Its files that ComfyUI does not have, by their paths in `models/`.
    pub missing: Vec<&'a str>,
}

#[derive(Debug, Serialize)]
pub struct ListedTool<'a> {
    pub id: &'a str,
    pub kind: ToolKind,
    /// What it does with a picture: `upscale` or `cutout`.
    pub does: Operation,
    pub name: &'a str,
    /// Whether it can be run: ComfyUI has its files and its nodes.
    pub available: bool,
    /// Its files that ComfyUI does not have, by their paths in `models/`.
    pub missing: Vec<&'a str>,
    /// Whether ComfyUI has the nodes it is run by.
    pub nodes: bool,
}

#[derive(Debug, Serialize)]
pub struct Listed<'a> {
    pub id: &'a str,
    pub family: Family,
    pub name: &'a str,
    /// Whether it can be drawn with: ComfyUI has every file and node it cannot do without.
    pub available: bool,
    /// The files it cannot do without that ComfyUI does not have, by their paths in `models/`.
    pub missing: Vec<&'a str>,
    /// Required ComfyUI nodes (or inputs) missing for this model when ComfyUI answered.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missing_nodes: Vec<&'static str>,
    /// For `ideogram-4.6`, whether a Magic Prompt LoRA is installed and its node is available.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub magic_prompt: Option<bool>,
    pub recommended: &'a Settings,
    /// How a draft is drawn: none for a model that edits pictures.
    pub gacha: Option<Gacha>,
    /// How many pictures an edit by it takes at most: none for a model that draws gachas.
    pub pictures: usize,
}

/// The models and the tools of `catalog`, with what `installed` says ComfyUI has, or why it
/// could not say, and whether it has the nodes of an inpaint, of Ideogram 4.6, and those of
/// each kind of tool (`nodes`).
#[must_use]
pub fn answer<'a>(
    catalog: &'a Catalog,
    installed: &'a Result<Installed, String>,
    inpaint: bool,
    ideogram46: Ideogram46Support,
    nodes: &dyn Fn(ToolKind) -> bool,
) -> Answer<'a> {
    let has = |path: &str| {
        installed
            .as_ref()
            .is_ok_and(|installed| installed.has(path))
    };
    Answer {
        comfyui_error: installed.as_ref().err().map(String::as_str),
        inpaint,
        models: catalog
            .models
            .iter()
            .map(|model| {
                let missing = model.missing(has);
                let (missing_nodes, magic_prompt) = if model.family == Family::Ideogram46 {
                    let mp_lora = model.magic_prompt_lora();
                    let mp_present = mp_lora.is_some_and(|used| has(&used.path));
                    let needs_mp = mp_lora.is_some_and(|used| !used.optional || has(&used.path));
                    let missing_nodes = if installed.is_ok() {
                        ideogram46.missing_reasons(needs_mp)
                    } else {
                        Vec::new()
                    };
                    (
                        missing_nodes,
                        Some(installed.is_ok() && mp_present && ideogram46.magic_prompt),
                    )
                } else {
                    (Vec::new(), None)
                };
                Listed {
                    id: &model.id,
                    family: model.family,
                    name: &model.name,
                    available: missing.is_empty() && missing_nodes.is_empty(),
                    missing,
                    missing_nodes,
                    magic_prompt,
                    recommended: &model.recommended,
                    gacha: model.gacha,
                    pictures: crate::orders::most_pictures(model.family),
                }
            })
            .collect(),
        tools: catalog
            .tools
            .iter()
            .map(|tool| {
                let nodes = installed.is_ok() && nodes(tool.kind);
                let missing = tool.missing(|path| {
                    installed
                        .as_ref()
                        .is_ok_and(|inst| crate::comfyui::tool_has_file(inst, nodes, path))
                });
                ListedTool {
                    id: &tool.id,
                    kind: tool.kind,
                    does: tool.kind.operation(),
                    name: &tool.name,
                    available: missing.is_empty() && nodes,
                    missing,
                    nodes,
                }
            })
            .collect(),
        controlnets: catalog
            .controlnets
            .iter()
            .map(|cn| {
                let missing = cn.missing(has);
                ListedControlNet {
                    id: &cn.id,
                    family: cn.family,
                    name: &cn.name,
                    kind: cn.kind.kind_name(),
                    types: cn.kind.types(),
                    available: missing.is_empty(),
                    missing,
                }
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::comfyui::Lister;
    use serde_json::json;

    const SUM: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn catalog() -> Catalog {
        image_desk_catalog::parse(&format!(
            "\
files:
  diffusion_models/one.safetensors: {{url: https://example.com/one, sha256: {SUM}, size: 1, role: model}}
  diffusion_models/two.safetensors: {{url: https://example.com/two, sha256: {SUM}, size: 1, role: model}}
  text_encoders/te.safetensors: {{url: https://example.com/te, sha256: {SUM}, size: 1, role: text_encoder}}
  vae/vae.safetensors: {{url: https://example.com/vae, sha256: {SUM}, size: 1, role: vae}}
  loras/style.safetensors: {{url: https://example.com/style, sha256: {SUM}, size: 1, role: lora}}
  diffusion_models/sr.safetensors: {{url: https://example.com/sr, sha256: {SUM}, size: 1, role: model}}
  ben3/ben3.pth: {{url: https://example.com/ben3, sha256: {SUM}, size: 1, role: model}}
tools:
  - id: sr
    kind: kandinsky-imagesr
    name: SR
    files: [{{path: diffusion_models/sr.safetensors}}, {{path: vae/vae.safetensors}}]
  - id: ben3
    kind: ben3
    name: BEN3
    files: [{{path: ben3/ben3.pth}}]
models:
  - id: one
    family: anima
    name: One
    files:
      - path: diffusion_models/one.safetensors
      - path: text_encoders/te.safetensors
      - path: vae/vae.safetensors
      - path: loras/style.safetensors
        optional: true
    recommended: {{width: 1024, height: 1024, steps: 10, cfg: 1, sampler: euler, scheduler: simple}}
    gacha: {{cut: 0.4}}
  - id: two
    family: moss-image
    name: Two
    files:
      - path: diffusion_models/two.safetensors
      - path: text_encoders/te.safetensors
      - path: vae/vae.safetensors
    recommended: {{width: 1024, height: 1024, steps: 30, cfg: 4.5, sampler: er_sde, scheduler: simple}}
    gacha: {{cut: 0.3}}
"
        ))
        .unwrap()
    }

    /// ComfyUI with the first model's files but the optional LoRA, and no second model.
    fn installed() -> Installed {
        let mut installed = Installed::default();
        for (node, input, name) in [
            ("UNETLoader", "unet_name", "one.safetensors"),
            ("UNETLoader", "unet_name", "sr.safetensors"),
            ("CLIPLoader", "clip_name", "te.safetensors"),
            ("VAELoader", "vae_name", "vae.safetensors"),
        ] {
            installed.insert(Lister { node, input }, [name.to_owned()]);
        }
        installed
    }

    #[test]
    fn a_model_whose_files_comfyui_has_can_be_drawn_with_and_the_others_say_what_they_lack() {
        let catalog = catalog();
        let installed = Ok(installed());
        let answer = serde_json::to_value(answer(
            &catalog,
            &installed,
            true,
            Ideogram46Support::ALL,
            &|_| true,
        ))
        .unwrap();
        assert_eq!(
            answer,
            json!({
                "comfyui_error": null,
                "inpaint": true,
                "models": [
                    {
                        "id": "one",
                        "family": "anima",
                        "name": "One",
                        "available": true,
                        "missing": [],
                        "recommended": {"width": 1024, "height": 1024, "steps": 10, "cfg": 1.0, "sampler": "euler", "scheduler": "simple"},
                        "gacha": {"cut": 0.4},
                        "pictures": 0,
                    },
                    {
                        "id": "two",
                        "family": "moss-image",
                        "name": "Two",
                        "available": false,
                        "missing": ["diffusion_models/two.safetensors"],
                        "recommended": {"width": 1024, "height": 1024, "steps": 30, "cfg": 4.5, "sampler": "er_sde", "scheduler": "simple"},
                        "gacha": {"cut": 0.3},
                        "pictures": 0,
                    },
                ],
                "tools": [
                    {
                        "id": "sr",
                        "kind": "kandinsky-imagesr",
                        "does": "upscale",
                        "name": "SR",
                        "available": true,
                        "missing": [],
                        "nodes": true,
                    },
                    {
                        "id": "ben3",
                        "kind": "ben3",
                        "does": "cutout",
                        "name": "BEN3",
                        "available": false,
                        "missing": ["ben3/ben3.pth"],
                        "nodes": true,
                    },
                ],
                "controlnets": [],
            })
        );
    }

    #[test]
    fn a_tool_whose_nodes_comfyui_lacks_cannot_be_run_and_says_so() {
        let catalog = catalog();
        let installed = Ok(installed());
        let has = |kind: ToolKind| kind != ToolKind::KandinskyImageSr;
        let answer = answer(&catalog, &installed, true, Ideogram46Support::ALL, &has);
        let sr = &answer.tools[0];
        assert_eq!((sr.id, sr.nodes, sr.available), ("sr", false, false));
        assert!(sr.missing.is_empty(), "its files are there");
    }

    #[test]
    fn when_comfyui_cannot_tell_its_files_every_model_is_listed_and_none_can_be_drawn_with() {
        let catalog = catalog();
        let failed = Err("http://127.0.0.1:8188/object_info/UNETLoader: refused".to_owned());
        let answer = answer(
            &catalog,
            &failed,
            false,
            Ideogram46Support::default(),
            &|_| false,
        );
        assert_eq!(
            answer.comfyui_error,
            Some("http://127.0.0.1:8188/object_info/UNETLoader: refused")
        );
        assert_eq!(answer.models.len(), 2);
        assert!(answer.models.iter().all(|model| !model.available));
        assert!(answer.tools.iter().all(|tool| !tool.available));
        assert_eq!(
            answer.models[0].missing,
            [
                "diffusion_models/one.safetensors",
                "text_encoders/te.safetensors",
                "vae/vae.safetensors"
            ]
        );
    }

    #[test]
    fn ideogram_46_model_is_unavailable_with_reasons_when_v048_nodes_are_missing() {
        let catalog = image_desk_catalog::parse(&format!(
            "\
files:
  diffusion_models/ideogram-4.6.safetensors: {{url: https://example.com/m, sha256: {SUM}, size: 1, role: model}}
  text_encoders/qwen3vl.safetensors: {{url: https://example.com/te, sha256: {SUM}, size: 1, role: text_encoder}}
  vae/flux2-vae.safetensors: {{url: https://example.com/vae, sha256: {SUM}, size: 1, role: vae}}
  loras/Ideogram-4.6/magic.safetensors: {{url: https://example.com/mp, sha256: {SUM}, size: 1, role: lora}}
models:
  - id: ideogram-4.6-base
    family: ideogram-4.6
    name: Ideogram 4.6
    files:
      - path: diffusion_models/ideogram-4.6.safetensors
      - path: text_encoders/qwen3vl.safetensors
      - path: vae/flux2-vae.safetensors
      - path: loras/Ideogram-4.6/magic.safetensors
        target: magic-prompt
    recommended: {{width: 1024, height: 1024, steps: 12, cfg: 1, sampler: euler, scheduler: simple}}
"
        ))
        .unwrap();
        let mut inst = Installed::default();
        for (node, input, name) in [
            ("UNETLoader", "unet_name", "ideogram-4.6.safetensors"),
            ("CLIPLoader", "clip_name", "qwen3vl.safetensors"),
            ("VAELoader", "vae_name", "flux2-vae.safetensors"),
            (
                "LoraLoaderModelOnly",
                "lora_name",
                "Ideogram-4.6/magic.safetensors",
            ),
        ] {
            inst.insert(Lister { node, input }, [name.to_owned()]);
        }
        let installed = Ok(inst);
        // ComfyUI v0.47 lacks scheduler.alpha, snapback, magic_prompt
        let v047 = answer(
            &catalog,
            &installed,
            false,
            Ideogram46Support::default(),
            &|_| false,
        );
        let model = &v047.models[0];
        assert!(!model.available);
        assert!(model.missing.is_empty());
        assert_eq!(
            model.missing_nodes,
            [
                "Ideogram4Scheduler (alpha)",
                "Ideogram46Snapback",
                "Ideogram46MagicPrompt"
            ]
        );
        assert_eq!(model.magic_prompt, Some(false));

        // ComfyUI v0.48 has all nodes
        let v048 = answer(&catalog, &installed, false, Ideogram46Support::ALL, &|_| {
            false
        });
        let model = &v048.models[0];
        assert!(model.available);
        assert!(model.missing_nodes.is_empty());
        assert_eq!(model.magic_prompt, Some(true));
        assert_eq!(model.pictures, 10);
    }
}
