//! The answer to `GET /api/models`: the models of the catalogs, each told whether ComfyUI has
//! the files it cannot be drawn without.
use image_desk_catalog::{Catalog, Family, Gacha, Settings};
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

/// The models of `catalog`, with what `installed` says ComfyUI has, or why it could not say.
#[must_use]
pub fn answer<'a>(
    catalog: &'a Catalog,
    installed: &'a Result<Installed, String>,
    inpaint: bool,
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
        let answer = serde_json::to_value(answer(&catalog, &installed, true)).unwrap();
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
            })
        );
    }

    #[test]
    fn when_comfyui_cannot_tell_its_files_every_model_is_listed_and_none_can_be_drawn_with() {
        let catalog = catalog();
        let failed = Err("http://127.0.0.1:8188/object_info/UNETLoader: refused".to_owned());
        let answer = answer(&catalog, &failed, false);
        assert_eq!(
            answer.comfyui_error,
            Some("http://127.0.0.1:8188/object_info/UNETLoader: refused")
        );
        assert_eq!(answer.models.len(), 2);
        assert!(answer.models.iter().all(|model| !model.available));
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
