//! The models the binary offers (`GET /api/models`): those of the catalogs its settings name,
//! each told whether the ComfyUI it is set to has the files it cannot be drawn without.
use serde_json::Value;
use std::path::Path;

use server::Server;

#[path = "support/comfyui.rs"]
mod comfyui;
#[path = "support/listing.rs"]
mod listing;
#[path = "support/server.rs"]
mod server;

const SUM: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// A catalog of one made-up model, `id`, that loads the checkpoint `{id}.safetensors`.
fn catalog(id: &str) -> String {
    format!(
        "\
files:
  checkpoints/{id}.safetensors:
    url: https://example.com/{id}.safetensors
    sha256: {SUM}
    size: 100
    role: model
models:
  - id: {id}
    family: sdxl
    name: Extra {id}
    files:
      - path: checkpoints/{id}.safetensors
    recommended: {{width: 1024, height: 1024, steps: 20, cfg: 5, sampler: euler, scheduler: normal}}
    gacha: {{cut: 0.3}}
"
    )
}

/// A catalog of two Anima models sharing a text encoder and a VAE.
fn base_catalog() -> String {
    format!(
        "\
files:
  diffusion_models/anima-turbo-v1.2.safetensors:
    url: https://example.com/anima-turbo-v1.2.safetensors
    sha256: {SUM}
    size: 100
    role: model
  diffusion_models/anima-aesthetic-v1.1.safetensors:
    url: https://example.com/anima-aesthetic-v1.1.safetensors
    sha256: {SUM}
    size: 100
    role: model
  text_encoders/qwen_3_06b_base.safetensors:
    url: https://example.com/qwen_3_06b_base.safetensors
    sha256: {SUM}
    size: 100
    role: text_encoder
  vae/qwen_image_vae.safetensors:
    url: https://example.com/qwen_image_vae.safetensors
    sha256: {SUM}
    size: 100
    role: vae
models:
  - id: anima-turbo-v1.2
    family: anima
    name: Anima Turbo
    files:
      - path: diffusion_models/anima-turbo-v1.2.safetensors
      - path: text_encoders/qwen_3_06b_base.safetensors
      - path: vae/qwen_image_vae.safetensors
    recommended: {{width: 1024, height: 1024, steps: 20, cfg: 4, sampler: er_sde, scheduler: simple}}
    gacha: {{cut: 0.4}}
  - id: anima-aesthetic-v1.1
    family: anima
    name: Anima Aesthetic
    files:
      - path: diffusion_models/anima-aesthetic-v1.1.safetensors
      - path: text_encoders/qwen_3_06b_base.safetensors
      - path: vae/qwen_image_vae.safetensors
    recommended: {{width: 1024, height: 1024, steps: 20, cfg: 4, sampler: er_sde, scheduler: simple}}
    gacha: {{cut: 0.4}}
"
    )
}

/// The binary at home in `home`, with `settings` in its settings file.
fn start(home: &Path, settings: &str) -> Server {
    let folder = home.join("settings");
    std::fs::create_dir_all(&folder).expect("the settings folder can be made");
    let file = folder.join("config.yaml");
    std::fs::write(&file, settings).expect("the settings can be written");
    Server::start(home, |command| {
        command.arg("--config").arg(&file);
    })
}

async fn models(server: &Server) -> Value {
    let answer = reqwest::get(server.url("/api/models"))
        .await
        .expect("the server answers");
    assert_eq!(answer.status(), 200, "the models are not told");
    answer.json().await.expect("the models are JSON")
}

/// The model of `id` in the answer.
fn model<'a>(answer: &'a Value, id: &str) -> &'a Value {
    answer["models"]
        .as_array()
        .expect("the answer lists models")
        .iter()
        .find(|model| model["id"] == id)
        .unwrap_or_else(|| panic!("no model {id}: {answer}"))
}

// the stand-in answers while the test waits for the binary to start
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_catalogs_of_the_settings_are_offered_and_only_what_comfyui_has_can_be_drawn_with() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("settings")).unwrap();
    std::fs::write(home.path().join("settings/base.yaml"), base_catalog()).unwrap();
    std::fs::write(
        home.path().join("settings/extra.yaml"),
        catalog("extra-file"),
    )
    .unwrap();
    let comfyui = comfyui::start(
        &[
            (
                "UNETLoader",
                "unet_name",
                &["anima-turbo-v1.2.safetensors", "unrelated.safetensors"],
            ),
            ("CLIPLoader", "clip_name", &["qwen_3_06b_base.safetensors"]),
            (
                "VAELoader",
                "vae_name",
                &["qwen_image_vae.safetensors", "pixel_space"],
            ),
            (
                "CheckpointLoaderSimple",
                "ckpt_name",
                &["extra-file.safetensors"],
            ),
        ],
        &[("/catalogs/extra.yaml", catalog("extra-web"))],
    )
    .await;
    let server = start(
        home.path(),
        &format!(
            "comfyui: {comfyui}/\ncatalogs:\n  - base.yaml\n  - extra.yaml\n  - {comfyui}/catalogs/extra.yaml\n"
        ),
    );

    let answer = models(&server).await;
    assert_eq!(answer["comfyui_error"], Value::Null, "{answer}");
    let ids: Vec<_> = answer["models"]
        .as_array()
        .unwrap()
        .iter()
        .map(|model| model["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        ids,
        [
            "anima-turbo-v1.2",
            "anima-aesthetic-v1.1",
            "extra-file",
            "extra-web",
        ]
    );

    let available: Vec<_> = answer["models"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|model| model["available"] == true)
        .map(|model| model["id"].as_str().unwrap())
        .collect();
    assert_eq!(available, ["anima-turbo-v1.2", "extra-file"], "{answer}");
    let turbo = model(&answer, "anima-turbo-v1.2");
    assert_eq!(turbo["missing"], serde_json::json!([]));
    assert_eq!(turbo["gacha"], serde_json::json!({"cut": 0.4}));
    assert_eq!(
        model(&answer, "anima-aesthetic-v1.1")["missing"],
        serde_json::json!(["diffusion_models/anima-aesthetic-v1.1.safetensors"])
    );
    assert_eq!(
        model(&answer, "extra-web")["missing"],
        serde_json::json!(["checkpoints/extra-web.safetensors"])
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_an_answer_from_comfyui_every_model_is_offered_and_none_can_be_drawn_with() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home.path().join("settings")).unwrap();
    std::fs::write(home.path().join("settings/base.yaml"), base_catalog()).unwrap();
    // a port below 1024, which nothing the tests start can take
    let closed = 9;
    let server = start(
        home.path(),
        &format!("comfyui: http://127.0.0.1:{closed}\ncatalogs:\n  - base.yaml\n"),
    );

    let answer = models(&server).await;
    let error = answer["comfyui_error"].as_str().unwrap_or_default();
    assert!(error.contains(&format!("127.0.0.1:{closed}")), "{answer}");
    let models = answer["models"].as_array().unwrap();
    assert_eq!(models.len(), 2);
    assert!(
        models.iter().all(|model| model["available"] == false),
        "{answer}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_catalogs_the_server_starts_with_no_models() {
    let home = tempfile::tempdir().unwrap();
    let comfyui = comfyui::start(&[], &[]).await;
    let server = start(home.path(), &format!("comfyui: {comfyui}/\n"));

    let answer = models(&server).await;
    assert_eq!(answer["comfyui_error"], Value::Null, "{answer}");
    assert_eq!(answer["models"], serde_json::json!([]));
    assert_eq!(answer["tools"], serde_json::json!([]));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ideogram_46_models_require_comfyui_v048_nodes_and_report_reasons_when_missing() {
    let catalog_yaml = format!(
        "\
files:
  diffusion_models/ideogram-4.6.safetensors: {{url: https://example.com/m, sha256: {SUM}, size: 100, role: model}}
  text_encoders/qwen3vl.safetensors: {{url: https://example.com/te, sha256: {SUM}, size: 100, role: text_encoder}}
  vae/flux2-vae.safetensors: {{url: https://example.com/vae, sha256: {SUM}, size: 100, role: vae}}
  loras/Ideogram-4.6/magic.safetensors: {{url: https://example.com/mp, sha256: {SUM}, size: 100, role: lora}}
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
    );

    // ComfyUI v0.47: files present, Ideogram4Scheduler lacks `alpha`, no Snapback/MagicPrompt
    let home_v047 = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home_v047.path().join("settings")).unwrap();
    std::fs::write(home_v047.path().join("settings/cat.yaml"), &catalog_yaml).unwrap();
    let v047 = comfyui::start(
        &[
            ("UNETLoader", "unet_name", &["ideogram-4.6.safetensors"]),
            ("CLIPLoader", "clip_name", &["qwen3vl.safetensors"]),
            ("VAELoader", "vae_name", &["flux2-vae.safetensors"]),
            (
                "LoraLoaderModelOnly",
                "lora_name",
                &["Ideogram-4.6/magic.safetensors"],
            ),
            ("Ideogram4Scheduler", "steps", &[]),
        ],
        &[],
    )
    .await;
    let server_v047 = start(
        home_v047.path(),
        &format!("comfyui: {v047}/\ncatalogs:\n  - cat.yaml\n"),
    );
    let ans_v047 = models(&server_v047).await;
    let m47 = model(&ans_v047, "ideogram-4.6-base");
    assert_eq!(m47["available"], false, "{m47}");
    assert_eq!(m47["missing"], serde_json::json!([]));
    assert_eq!(
        m47["missing_nodes"],
        serde_json::json!([
            "Ideogram4Scheduler (alpha)",
            "Ideogram46Snapback",
            "Ideogram46MagicPrompt"
        ])
    );

    // ComfyUI v0.48: all nodes present -> available and magic_prompt ready
    let home_v048 = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(home_v048.path().join("settings")).unwrap();
    std::fs::write(home_v048.path().join("settings/cat.yaml"), &catalog_yaml).unwrap();
    let v048 = comfyui::start(
        &[
            ("UNETLoader", "unet_name", &["ideogram-4.6.safetensors"]),
            ("CLIPLoader", "clip_name", &["qwen3vl.safetensors"]),
            ("VAELoader", "vae_name", &["flux2-vae.safetensors"]),
            (
                "LoraLoaderModelOnly",
                "lora_name",
                &["Ideogram-4.6/magic.safetensors"],
            ),
            ("Ideogram4Scheduler", "alpha", &[]),
            ("Ideogram46Snapback", "image", &[]),
            ("Ideogram46MagicPrompt", "clip", &[]),
        ],
        &[],
    )
    .await;
    let server_v048 = start(
        home_v048.path(),
        &format!("comfyui: {v048}/\ncatalogs:\n  - cat.yaml\n"),
    );
    let ans_v048 = models(&server_v048).await;
    let m48 = model(&ans_v048, "ideogram-4.6-base");
    assert_eq!(m48["available"], true, "{m48}");
    assert_eq!(m48["magic_prompt"], true, "{m48}");
    assert!(m48.get("missing_nodes").is_none(), "{m48}");
}
