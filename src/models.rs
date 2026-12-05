//! The answer to `GET /api/models`: the models and the tools of the catalogs, each told whether
//! ComfyUI has the files (and a tool the nodes) it cannot do without.
use image_desk_catalog::{Catalog, ControlNetType, Family, Gacha, Operation, Settings, ToolKind};
use serde::Serialize;

use crate::comfyui::Installed;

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
    /// Whether it can be drawn with: ComfyUI has every file it cannot do without.
    pub available: bool,
    /// The files it cannot do without that ComfyUI does not have, by their paths in `models/`.
    pub missing: Vec<&'a str>,
    pub recommended: &'a Settings,
    /// How a draft is drawn: none for a model that edits pictures.
    pub gacha: Option<Gacha>,
    /// How many pictures an edit by it takes at most: none for a model that draws gachas.
    pub pictures: usize,
}

/// The models and the tools of `catalog`, with what `installed` says ComfyUI has, or why it
/// could not say, and whether it has the nodes of an inpaint and those of each kind of tool
/// (`nodes`).
#[must_use]
pub fn answer<'a>(
    catalog: &'a Catalog,
    installed: &'a Result<Installed, String>,
    inpaint: bool,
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
                Listed {
                    id: &model.id,
                    family: model.family,
                    name: &model.name,
                    available: missing.is_empty(),
                    missing,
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
        let answer = serde_json::to_value(answer(&catalog, &installed, true, &|_| true)).unwrap();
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
        let answer = answer(&catalog, &installed, true, &has);
        let sr = &answer.tools[0];
        assert_eq!((sr.id, sr.nodes, sr.available), ("sr", false, false));
        assert!(sr.missing.is_empty(), "its files are there");
    }

    #[test]
    fn when_comfyui_cannot_tell_its_files_every_model_is_listed_and_none_can_be_drawn_with() {
        let catalog = catalog();
        let failed = Err("http://127.0.0.1:8188/object_info/UNETLoader: refused".to_owned());
        let answer = answer(&catalog, &failed, false, &|_| false);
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
}
