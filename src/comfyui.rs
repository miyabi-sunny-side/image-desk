//! What the desk asks of `ComfyUI`, through its standard API: which model files it has. Its
//! loader nodes list the files of their folders (`GET /object_info/{node}`), which plain
//! `ComfyUI` and a router in front of it both answer.
use serde_json::Value;
use std::collections::{HashMap, HashSet};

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
        "vae" => lister("VAELoader", "vae_name"),
        "vae_approx" => return Some((lister("VAELoader", "vae_name"), tiny(inside))),
        "loras" => lister("LoraLoaderModelOnly", "lora_name"),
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

/// The names `object_info`, the answer to `GET /object_info/{node}`, lists for `lister`: none
/// when the node is not there.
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
        // ComfyUI on Windows lists the files of a subfolder with backslashes
        .map(|name| name.replace('\\', "/"))
        .collect()
}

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
}

/// The model files `ComfyUI` has, by the lists of its loaders.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Installed {
    lists: HashMap<Lister, HashSet<String>>,
}

impl Installed {
    /// Notes the names a lister listed.
    pub fn insert(&mut self, lister: Lister, names: impl IntoIterator<Item = String>) {
        self.lists.entry(lister).or_default().extend(names);
    }

    /// Whether `ComfyUI` has the file at `path` inside `models/`.
    #[must_use]
    pub fn has(&self, path: &str) -> bool {
        lister(path).is_some_and(|(by, name)| {
            self.lists
                .get(&by)
                .is_some_and(|names| names.contains(&name))
        })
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
            ["a.safetensors", "Sub/b.safetensors", "pixel_space"]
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
}
