//! Integration tests for SAM 3D Body pose extraction and MiniMini-H3 + VGGT turnaround APIs:
//! missing-node/model rejection (503), validation errors (400), and turnaround lifecycle.
use serde_json::{Value, json};

use listing::Listed;
use painter::Painter;
use server::Server;

#[path = "support/listing.rs"]
mod listing;
#[path = "support/painter.rs"]
mod painter;
#[path = "support/painter_graphs.rs"]
mod painter_graphs;
#[path = "support/server.rs"]
mod server;

const SUM: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn catalog() -> String {
    let file = |role: &str| {
        format!("{{url: https://example.com/f, sha256: {SUM}, size: 1, role: {role}}}")
    };
    format!(
        "\
files:
  detection/sam_3d_body_dinov3_bf16.safetensors: {model}
  diffusion_models/minimini-h3-fl2va-svdq-v1.0.safetensors: {model}
  loras/minimax_h3_flf2v_lora_v1.safetensors: {lora}
  text_encoders/qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors: {te}
  vae/minimax_h3_video_vae_fp16.safetensors: {vae}
  vggt/vggt-1b.safetensors: {model}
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
",
        model = file("model"),
        lora = file("lora"),
        te = file("text_encoder"),
        vae = file("vae"),
    )
}

const LISTS_EMPTY: &[Listed] = &[];

const LISTS_FULL: &[Listed] = &[
    (
        "SAM3DBody_Loader",
        "model_file",
        &["sam_3d_body_dinov3_bf16.safetensors"],
    ),
    ("SAM3DBody_Predict", "image", &[]),
    ("SAM3DBody_Render", "pose_data", &[]),
    ("BuildPoseFile", "pose_data", &[]),
    ("SaveGLB", "mesh", &[]),
    (
        "UNETLoader",
        "unet_name",
        &["minimini-h3-fl2va-svdq-v1.0.safetensors"],
    ),
    (
        "OrbitX2VLoadH3UNET",
        "unet_name",
        &["minimini-h3-fl2va-svdq-v1.0.safetensors"],
    ),
    (
        "LoraLoaderModelOnly",
        "lora_name",
        &["minimax_h3_flf2v_lora_v1.safetensors"],
    ),
    (
        "CLIPLoader",
        "clip_name",
        &["qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors"],
    ),
    (
        "VAELoader",
        "vae_name",
        &["minimax_h3_video_vae_fp16.safetensors"],
    ),
    ("MiniMaxH3ImageToVideo", "prompt", &[]),
    ("CreateVideo", "images", &[]),
    ("SaveVideo", "video", &[]),
    ("VideoPoseEstimator", "frames", &[]),
];

fn png() -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, 8, 8);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("header");
    writer
        .write_image_data(&[180u8; 8 * 8 * 3])
        .expect("pixels");
    writer.finish().expect("png");
    out
}

async fn start_env(lists: &[Listed]) -> (tempfile::TempDir, Painter, Server) {
    let home = tempfile::tempdir().expect("tempdir");
    let painter = Painter::start(lists, false).await;
    std::fs::write(home.path().join("catalog.yaml"), catalog()).expect("catalog");
    let settings = home.path().join("config.yaml");
    std::fs::write(
        &settings,
        format!(
            "comfyui: {}\ncatalogs: [catalog.yaml]\nmanage_models: false\n",
            painter.address
        ),
    )
    .expect("settings");
    let server = Server::start(home.path(), |command| {
        command.arg("--config").arg(&settings);
    });
    (home, painter, server)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn missing_nodes_reject_pose_extract_and_turnaround_with_503() {
    let (_home, painter, server) = start_env(LISTS_EMPTY).await;
    let http = reqwest::Client::new();

    // /api/models reports all three tools as unavailable with nodes: false.
    let models: Value = http
        .get(server.url("/api/models"))
        .send()
        .await
        .expect("models")
        .json()
        .await
        .expect("models json");
    let tools = models["tools"].as_array().expect("tools");
    assert_eq!(tools.len(), 3);
    assert!(
        tools
            .iter()
            .all(|t| t["available"] == false && t["nodes"] == false)
    );

    // Import a picture onto the shelf first.
    let imported: Value = http
        .post(server.url("/api/imports?name=src.png"))
        .header("content-type", "image/png")
        .body(png())
        .send()
        .await
        .expect("import final")
        .json()
        .await
        .expect("import json");
    let pic_id = imported["id"].as_i64().expect("pic id");

    // Pose extraction is refused with 503 when SAM 3D Body nodes are absent.
    let resp = http
        .post(server.url("/api/poses/extract"))
        .json(&json!({ "picture": pic_id }))
        .send()
        .await
        .expect("extract");
    assert_eq!(resp.status(), 503);

    // Turnaround creation validates frame_count (400) and rejects missing nodes (503).
    let bad_fc = http
        .post(server.url("/api/turnarounds"))
        .json(&json!({ "picture": pic_id, "frame_count": 4 }))
        .send()
        .await
        .expect("bad frame_count");
    assert_eq!(bad_fc.status(), 400);

    let missing_ta = http
        .post(server.url("/api/turnarounds"))
        .json(&json!({ "picture": pic_id, "frame_count": 12, "run_vggt": true }))
        .send()
        .await
        .expect("missing turnaround");
    assert_eq!(missing_ta.status(), 503);
    assert!(painter.prompts().is_empty());
    for id in painter.prompts() {
        let _ = painter.graph(&id);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn turnaround_api_creates_lists_cancels_and_deletes_when_tools_are_installed() {
    let (_home, painter, server) = start_env(LISTS_FULL).await;
    let http = reqwest::Client::new();

    // Hold the queue so the worker does not execute against the stub painter immediately.
    let hold = http
        .put(server.url("/api/hold"))
        .json(&json!({ "by": "test", "reason": "pause worker" }))
        .send()
        .await
        .expect("hold");
    assert!(hold.status().is_success());

    let imported: Value = http
        .post(server.url("/api/imports?name=char.png"))
        .header("content-type", "image/png")
        .body(png())
        .send()
        .await
        .expect("import final")
        .json()
        .await
        .expect("import json");
    let pic_id = imported["id"].as_i64().expect("pic id");

    let created_resp = http
        .post(server.url("/api/turnarounds"))
        .json(&json!({ "picture": pic_id, "frame_count": 12, "cutout": false, "run_vggt": true }))
        .send()
        .await
        .expect("create turnaround");
    assert_eq!(created_resp.status(), 202);
    let created: Value = created_resp.json().await.expect("created json");
    let ta_id = created["id"].as_i64().expect("ta id");
    assert_eq!(created["state"], "waiting");
    assert_eq!(created["vggt_state"], "idle");

    let list: Value = http
        .get(server.url("/api/turnarounds"))
        .send()
        .await
        .expect("list")
        .json()
        .await
        .expect("list json");
    assert_eq!(list["turnarounds"].as_array().unwrap().len(), 1);

    let cancelled: Value = http
        .post(server.url(&format!("/api/turnarounds/{ta_id}/cancel")))
        .send()
        .await
        .expect("cancel")
        .json()
        .await
        .expect("cancel json");
    assert_eq!(cancelled["state"], "cancelled");

    let deleted = http
        .delete(server.url(&format!("/api/turnarounds/{ta_id}")))
        .send()
        .await
        .expect("delete");
    assert_eq!(deleted.status(), 204);

    // Pose extraction queues cleanly when SAM 3D Body nodes & files are installed.
    let ext_resp = http
        .post(server.url("/api/poses/extract"))
        .json(&json!({ "picture": pic_id, "name": "Extracted Stand" }))
        .send()
        .await
        .expect("extract");
    assert_eq!(ext_resp.status(), 202);
    let ext: Value = ext_resp.json().await.expect("ext json");
    assert_eq!(ext["state"], "waiting");
    let ext_id = ext["id"].as_i64().expect("ext id");
    let fetched: Value = http
        .get(server.url(&format!("/api/poses/extract/{ext_id}")))
        .send()
        .await
        .expect("get ext")
        .json()
        .await
        .expect("get ext json");
    assert_eq!(fetched["name"], "Extracted Stand");
    assert!(painter.prompts().is_empty());
    for id in painter.prompts() {
        let _ = painter.graph(&id);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn turnaround_preserves_seed_and_saves_extracted_frame_onto_shelf() {
    let (_home, painter, server) = start_env(LISTS_FULL).await;
    let http = reqwest::Client::new();

    // Hold the queue while checking seed creation & validation
    http.put(server.url("/api/hold"))
        .json(&json!({ "by": "test", "reason": "pause worker" }))
        .send()
        .await
        .expect("hold");

    let imported: Value = http
        .post(server.url("/api/imports?name=hero.png"))
        .header("content-type", "image/png")
        .body(png())
        .send()
        .await
        .expect("import")
        .json()
        .await
        .expect("import json");
    let pic_id = imported["id"].as_i64().expect("pic id");

    let seeded_resp = http
        .post(server.url("/api/turnarounds"))
        .json(&json!({
            "picture": pic_id,
            "frame_count": 8,
            "cutout": false,
            "run_vggt": false,
            "seed": 777
        }))
        .send()
        .await
        .expect("create seeded");
    assert_eq!(seeded_resp.status(), 202);
    let seeded: Value = seeded_resp.json().await.expect("seeded json");
    assert_eq!(seeded["seed"], 777);
    let ta_id = seeded["id"].as_i64().expect("ta id");

    // Missing frame before completion returns 404 when trying to save frame 0 to shelf
    let missing_save = http
        .post(server.url(&format!("/api/turnarounds/{ta_id}/frames/0/save")))
        .send()
        .await
        .expect("missing frame save");
    assert_eq!(missing_save.status(), 404);

    // Resume the queue and wait for Step 1 completion, then save frame 0 onto the shelf
    let resumed = http
        .delete(server.url("/api/hold?by=test"))
        .send()
        .await
        .expect("resume");
    assert!(resumed.status().is_success());

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let cur: Value = http
            .get(server.url(&format!("/api/turnarounds/{ta_id}")))
            .send()
            .await
            .expect("get ta")
            .json()
            .await
            .expect("ta json");
        if cur["state"] == "done" {
            assert!(!cur["frames"].as_array().unwrap().is_empty());
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "turnaround did not complete: {cur}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }

    let prompts = painter.prompts();
    assert_eq!(prompts.len(), 1);
    let graph = painter.graph(&prompts[0]);
    assert_eq!(graph["noise"]["inputs"]["noise_seed"], json!(777));

    let save_resp = http
        .post(server.url(&format!("/api/turnarounds/{ta_id}/frames/0/save")))
        .send()
        .await
        .expect("save frame");
    assert_eq!(save_resp.status(), 201);
    let saved: Value = save_resp.json().await.expect("saved json");
    assert_eq!(saved["state"], "done");
    assert_eq!(saved["kind"], "import");
    assert_eq!(saved["width"], 768);
    assert_eq!(saved["height"], 768);
}
