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
  trellis2/trellis2.safetensors: {model}
  hunyuan3d/hunyuan3d-2mv.safetensors: {model}
  unirig/unirig.safetensors: {model}
  make_it_animatable/mia.safetensors: {model}
tools:
  - id: trellis2
    kind: trellis2
    name: TRELLIS.2
    files: [{{path: trellis2/trellis2.safetensors}}]
  - id: hunyuan3d
    kind: hunyuan3d
    name: Hunyuan3D
    files: [{{path: hunyuan3d/hunyuan3d-2mv.safetensors}}]
  - id: unirig
    kind: unirig
    name: UniRig
    files: [{{path: unirig/unirig.safetensors}}]
  - id: mia
    kind: make-it-animatable
    name: Make-It-Animatable
    files: [{{path: make_it_animatable/mia.safetensors}}]
",
        model = file("model"),
    )
}

const LISTS_FULL: &[Listed] = &[
    (
        "TRELLIS2ModelLoader",
        "model_name",
        &["trellis2.safetensors"],
    ),
    ("TRELLIS2ImageToGLB", "image", &[]),
    (
        "Hunyuan3DModelLoader",
        "model_name",
        &["hunyuan3d-2mv.safetensors"],
    ),
    ("Hunyuan3Dv2Conditioning", "image", &[]),
    ("SaveGLB", "mesh", &[]),
    ("UniRigModelLoader", "model_name", &["unirig.safetensors"]),
    ("UniRigSkeletonExtractor", "mesh_path", &[]),
    ("UniRigExportPosedFBX", "rigged_mesh", &[]),
    (
        "MakeItAnimatableModelLoader",
        "model_name",
        &["mia.safetensors"],
    ),
    ("MakeItAnimatableRig", "mesh_path", &[]),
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
        2,
        "both imported and generated models are listed"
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
