//! Integration tests for 3D character models: `.glb`/`.fbx`/`.vrm` import validation, CRUD,
//! character linking & `ON DELETE SET NULL`, mesh generation + `UniRig` / Make-It-Animatable
//! backend checks, and re-rigging endpoint.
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
  diffusion_models/trellis_2_int8_convrot.safetensors: {model}
  clip_vision/dino_v3_L_naf_fp32.safetensors: {clip_vision}
  vae/trellis_2_shape_vae_bf16.safetensors: {vae}
  vae/trellis_2_texture_vae_bf16.safetensors: {vae}
  checkpoints/hunyuan3d-dit-v2-mv-turbo_fp16.safetensors: {model}
  unirig/skeleton.safetensors: {model}
  unirig/skin.safetensors: {model}
  make_it_animatable/mia.safetensors: {model}
  diffusion_models/minimini-h3-fl2va-svdq-v1.0.safetensors: {model}
  loras/minimax_h3_flf2v_lora_v1.safetensors: {lora}
  text_encoders/qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors: {te}
  vae/minimax_h3_video_vae_fp16.safetensors: {vae}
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
  - id: turnaround
    kind: minimini-h3-turnaround
    name: MiniMini-H3 360
    files:
      - path: diffusion_models/minimini-h3-fl2va-svdq-v1.0.safetensors
      - path: loras/minimax_h3_flf2v_lora_v1.safetensors
      - path: text_encoders/qwen3vl_32b_minimax_h3_nvfp4_awq.safetensors
      - path: vae/minimax_h3_video_vae_fp16.safetensors
",
        model = file("model"),
        lora = file("lora"),
        te = file("text_encoder"),
        vae = file("vae"),
        clip_vision = file("clip_vision"),
    )
}

const LISTS_FULL: &[Listed] = &[
    (
        "UNETLoader",
        "unet_name",
        &[
            "trellis_2_int8_convrot.safetensors",
            "minimini-h3-fl2va-svdq-v1.0.safetensors",
        ],
    ),
    (
        "CLIPVisionLoader",
        "clip_name",
        &["dino_v3_L_naf_fp32.safetensors"],
    ),
    (
        "VAELoader",
        "vae_name",
        &[
            "trellis_2_shape_vae_bf16.safetensors",
            "trellis_2_texture_vae_bf16.safetensors",
            "minimax_h3_video_vae_fp16.safetensors",
        ],
    ),
    ("Trellis2Conditioning", "clip_vision_model", &[]),
    ("EmptyTrellis2LatentStructure", "batch_size", &[]),
    ("VaeDecodeStructureTrellis2", "samples", &[]),
    ("Trellis2ShapeStage", "positive", &[]),
    ("VaeDecodeShapeTrellis", "samples", &[]),
    ("Trellis2TextureStage", "positive", &[]),
    ("VaeDecodeTextureTrellis", "samples", &[]),
    ("MeshSmoothNormals", "mesh", &[]),
    ("PaintMesh", "mesh", &[]),
    (
        "CheckpointLoaderSimple",
        "ckpt_name",
        &["hunyuan3d-dit-v2-mv-turbo_fp16.safetensors"],
    ),
    (
        "ImageOnlyCheckpointLoader",
        "ckpt_name",
        &["hunyuan3d-dit-v2-mv-turbo_fp16.safetensors"],
    ),
    ("CLIPVisionEncode", "clip_vision", &[]),
    ("Hunyuan3Dv2Conditioning", "clip_vision_output", &[]),
    ("Hunyuan3Dv2ConditioningMultiView", "front", &[]),
    ("EmptyLatentHunyuan3Dv2", "resolution", &[]),
    ("VAEDecodeHunyuan3D", "samples", &[]),
    ("VoxelToMesh", "voxel", &[]),
    ("SaveGLB", "mesh", &[]),
    ("UniRigLoadMesh", "file_path", &[]),
    ("UniRigLoadModel", "precision", &[]),
    ("UniRigAutoRig", "trimesh", &[]),
    ("MakeItAnimatableRig", "input_model_path", &[]),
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
    ("MiniMaxH3ImageToVideo", "prompt", &[]),
    ("CreateVideo", "images", &[]),
    ("SaveVideo", "video", &[]),
];

fn png() -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, 8, 8);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("header");
    writer
        .write_image_data(&[160u8; 8 * 8 * 3])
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

async fn assert_generate_and_delete(http: &reqwest::Client, server: &Server, model_id: i64) {
    let pic: Value = http
        .post(server.url("/api/imports?name=ref.png"))
        .header("content-type", "image/png")
        .body(png())
        .send()
        .await
        .expect("import pic")
        .json()
        .await
        .expect("pic json");
    let pic_id = pic["id"].as_i64().expect("pic id");

    let gen_resp = http
        .post(server.url("/api/models-3d/generate"))
        .json(&json!({
            "name": "Generated Alice",
            "picture": pic_id,
            "mesh_backend": "trellis2",
            "rig_backend": "unirig"
        }))
        .send()
        .await
        .expect("generate");
    assert_eq!(gen_resp.status(), 202, "generate returns 202 Accepted");
    let generated: Value = gen_resp.json().await.expect("gen json");
    assert_eq!(generated["state"], "waiting", "initial state is waiting");
    assert_eq!(
        generated["mesh_backend"], "trellis2",
        "mesh_backend recorded"
    );
    assert_eq!(generated["rig_backend"], "unirig", "rig_backend recorded");

    // Mesh-only generation (`rig_backend: "none"`) works without requiring rigging nodes.
    let mesh_only = http
        .post(server.url("/api/models-3d/generate"))
        .json(&json!({
            "name": "Mesh Only Bob",
            "picture": pic_id,
            "mesh_backend": "hunyuan3d",
            "rig_backend": "none"
        }))
        .send()
        .await
        .expect("mesh only generate");
    assert_eq!(mesh_only.status(), 202, "mesh-only generate returns 202");
    let mesh_only_json: Value = mesh_only.json().await.expect("mesh only json");
    assert_eq!(
        mesh_only_json["rig_backend"], "none",
        "mesh-only rig_backend recorded"
    );

    let list: Value = http
        .get(server.url("/api/models-3d"))
        .send()
        .await
        .expect("list")
        .json()
        .await
        .expect("list json");
    assert_eq!(
        list["models"].as_array().expect("models array").len(),
        3,
        "imported, rigged, and mesh-only models are listed"
    );

    let del = http
        .delete(server.url(&format!("/api/models-3d/{model_id}")))
        .send()
        .await
        .expect("delete");
    assert_eq!(del.status(), 204, "delete returns 204 No Content");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn models_3d_import_crud_generate_and_rerig_work() {
    let (_home, painter, server) = start_env(LISTS_FULL).await;
    let http = reqwest::Client::new();

    // Pause worker so queued generation jobs remain inspectable.
    let hold = http
        .put(server.url("/api/hold"))
        .json(&json!({ "by": "test", "reason": "pause worker" }))
        .send()
        .await
        .expect("hold");
    assert!(hold.status().is_success());

    // Invalid magic bytes & unsupported extension are rejected with 400.
    let bad_magic = http
        .post(server.url("/api/models-3d/import?filename=fake.glb"))
        .header("content-type", "application/octet-stream")
        .body(b"NOT_A_GLB".to_vec())
        .send()
        .await
        .expect("bad magic");
    assert_eq!(bad_magic.status(), 400);

    let bad_ext = http
        .post(server.url("/api/models-3d/import?filename=mesh.obj"))
        .header("content-type", "application/octet-stream")
        .body(b"glTF\x02\x00\x00\x00".to_vec())
        .send()
        .await
        .expect("bad ext");
    assert_eq!(bad_ext.status(), 400);

    // Valid unrigged GLB import -> stored as raw.glb, can be re-rigged!
    let glb_bytes = b"glTF\x02\x00\x00\x00{\"asset\":{\"version\":\"2.0\"}}".to_vec();
    let imp_resp = http
        .post(server.url("/api/models-3d/import?filename=hero.glb&name=Hero"))
        .header("content-type", "application/octet-stream")
        .body(glb_bytes.clone())
        .send()
        .await
        .expect("import glb");
    assert_eq!(imp_resp.status(), 201);
    let imported: Value = imp_resp.json().await.expect("imported json");
    let model_id = imported["id"].as_i64().expect("id");
    assert_eq!(imported["format"], "glb");
    assert_eq!(imported["rigged"], false);
    assert_eq!(imported["state"], "ready");

    // Download binary
    let file_resp = http
        .get(server.url(&format!("/api/models-3d/{model_id}/file?raw=1")))
        .send()
        .await
        .expect("file");
    assert_eq!(file_resp.status(), 200);
    assert_eq!(
        file_resp.bytes().await.unwrap().as_ref(),
        glb_bytes.as_slice()
    );

    // Patch name
    let patched: Value = http
        .patch(server.url(&format!("/api/models-3d/{model_id}")))
        .json(&json!({ "name": "Hero v2", "reading": "ひーろー" }))
        .send()
        .await
        .expect("patch")
        .json()
        .await
        .expect("patch json");
    assert_eq!(patched["name"], "Hero v2");

    // Re-rigging with Make-It-Animatable queues rigging cleanly
    let rerig_resp = http
        .post(server.url(&format!("/api/models-3d/{model_id}/rig")))
        .json(&json!({ "rig_backend": "make-it-animatable" }))
        .send()
        .await
        .expect("rerig");
    assert_eq!(rerig_resp.status(), 202);
    let rerig: Value = rerig_resp.json().await.expect("rerig json");
    assert_eq!(rerig["state"], "rigging");
    assert_eq!(rerig["rig_backend"], "make-it-animatable");

    assert_generate_and_delete(&http, &server, model_id).await;

    assert!(painter.prompts().is_empty());
    for id in painter.prompts() {
        let _ = painter.graph(&id);
    }
}

async fn assert_turnaround_generate_validation(http: &reqwest::Client, server: &Server) {
    let missing_ta = http
        .post(server.url("/api/models-3d/generate"))
        .json(&json!({
            "name": "Missing TA Model",
            "turnaround_id": 999_999,
            "mesh_backend": "trellis2",
            "rig_backend": "unirig"
        }))
        .send()
        .await
        .expect("missing ta");
    assert_eq!(
        missing_ta.status(),
        404,
        "nonexistent turnaround returns 404"
    );

    let pic: Value = http
        .post(server.url("/api/imports?name=ref2.png"))
        .header("content-type", "image/png")
        .body(png())
        .send()
        .await
        .expect("import pic")
        .json()
        .await
        .expect("pic json");
    let pic_id = pic["id"].as_i64().expect("pic id");

    let ta: Value = http
        .post(server.url("/api/turnarounds"))
        .json(&json!({ "picture": pic_id, "frame_count": 8, "run_vggt": false }))
        .send()
        .await
        .expect("create turnaround")
        .json()
        .await
        .expect("ta json");
    let ta_id = ta["id"].as_i64().expect("ta id");
    assert_eq!(
        ta["state"], "waiting",
        "newly created turnaround is waiting"
    );

    let incomplete_ta = http
        .post(server.url("/api/models-3d/generate"))
        .json(&json!({
            "name": "Incomplete TA Model",
            "turnaround_id": ta_id,
            "mesh_backend": "trellis2",
            "rig_backend": "unirig"
        }))
        .send()
        .await
        .expect("incomplete ta");
    assert_eq!(
        incomplete_ta.status(),
        409,
        "incomplete turnaround is refused with 409"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rig_validates_existence_and_active_state_and_generate_validates_turnaround() {
    let (_home, painter, server) = start_env(LISTS_FULL).await;
    let http = reqwest::Client::new();

    // Pause worker so queued jobs stay inspectable.
    let hold = http
        .put(server.url("/api/hold"))
        .json(&json!({ "by": "test", "reason": "pause worker" }))
        .send()
        .await
        .expect("hold");
    assert!(hold.status().is_success());

    // 1. Nonexistent model ID on /rig returns 404 (not 409).
    let missing_rig = http
        .post(server.url("/api/models-3d/999999/rig"))
        .json(&json!({ "rig_backend": "unirig" }))
        .send()
        .await
        .expect("missing rig");
    assert_eq!(missing_rig.status(), 404);

    // 2. Imported rigged FBX has has_raw=false and refuses /rig with 409.
    let fbx_resp = http
        .post(server.url("/api/models-3d/import?filename=avatar.fbx&name=RiggedFbx"))
        .header("content-type", "application/octet-stream")
        .body(b"Kaydara FBX Binary  \0\x1a\x00".to_vec())
        .send()
        .await
        .expect("import fbx");
    assert_eq!(fbx_resp.status(), 201);
    let fbx: Value = fbx_resp.json().await.expect("fbx json");
    let fbx_id = fbx["id"].as_i64().expect("fbx id");
    assert_eq!(fbx["has_raw"], false);
    let fbx_rerig = http
        .post(server.url(&format!("/api/models-3d/{fbx_id}/rig")))
        .json(&json!({ "rig_backend": "unirig" }))
        .send()
        .await
        .expect("fbx rerig");
    assert_eq!(fbx_rerig.status(), 409);

    // 3. Imported unrigged GLB has has_raw=true; once queued for rigging, a second /rig returns 409
    //    and does not overwrite its rig_backend.
    let glb_resp = http
        .post(server.url("/api/models-3d/import?filename=raw.glb&name=RawGlb"))
        .header("content-type", "application/octet-stream")
        .body(b"glTF\x02\x00\x00\x00{\"asset\":{\"version\":\"2.0\"}}".to_vec())
        .send()
        .await
        .expect("import glb");
    assert_eq!(glb_resp.status(), 201);
    let glb: Value = glb_resp.json().await.expect("glb json");
    let glb_id = glb["id"].as_i64().expect("glb id");
    assert_eq!(glb["has_raw"], true);

    let first_rig = http
        .post(server.url(&format!("/api/models-3d/{glb_id}/rig")))
        .json(&json!({ "rig_backend": "unirig" }))
        .send()
        .await
        .expect("first rig");
    assert_eq!(first_rig.status(), 202);

    let dup_rig = http
        .post(server.url(&format!("/api/models-3d/{glb_id}/rig")))
        .json(&json!({ "rig_backend": "make-it-animatable" }))
        .send()
        .await
        .expect("dup rig");
    assert_eq!(dup_rig.status(), 409);
    let fetched: Value = http
        .get(server.url(&format!("/api/models-3d/{glb_id}")))
        .send()
        .await
        .expect("get model")
        .json()
        .await
        .expect("model json");
    assert_eq!(fetched["state"], "rigging");
    assert_eq!(fetched["rig_backend"], "unirig");

    assert_turnaround_generate_validation(&http, &server).await;

    assert!(painter.prompts().is_empty());
}
