//! Integration tests for 3D poses: CRUD, PNG/ZIP import with security checks, and SDXL auxiliary
//! tag auto-attachment on `/api/gachas` and `/api/prompts/preview`.
use serde_json::{Value, json};
use std::io::{Cursor, Write as _};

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
  checkpoints/xl-one.safetensors: {model}
  diffusion_models/anima-one.safetensors: {model}
  text_encoders/te.safetensors: {te}
  vae/vae.safetensors: {vae}
models:
  - id: xl-one
    family: sdxl
    name: XL One
    files: [{{path: checkpoints/xl-one.safetensors}}]
    recommended: {{width: 1024, height: 1024, steps: 8, cfg: 5, sampler: euler, scheduler: normal}}
    gacha: {{cut: 0.3}}
  - id: anima-one
    family: anima
    name: Anima One
    files: [{{path: diffusion_models/anima-one.safetensors}}, {{path: text_encoders/te.safetensors}}, {{path: vae/vae.safetensors}}]
    recommended: {{width: 512, height: 768, steps: 8, cfg: 1, sampler: euler, scheduler: simple}}
    gacha: {{cut: 0.5}}
",
        model = file("model"),
        te = file("text_encoder"),
        vae = file("vae"),
    )
}

const LISTS: &[Listed] = &[
    (
        "CheckpointLoaderSimple",
        "ckpt_name",
        &["xl-one.safetensors"],
    ),
    ("UNETLoader", "unet_name", &["anima-one.safetensors"]),
    ("CLIPLoader", "clip_name", &["te.safetensors"]),
    ("VAELoader", "vae_name", &["vae.safetensors"]),
];

fn png(rgb: [u8; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, 8, 8);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("header");
    let pixels: Vec<u8> = (0..64).flat_map(|_| rgb).collect();
    writer.write_image_data(&pixels).expect("pixels");
    writer.finish().expect("png");
    out
}

fn make_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, data) in entries {
            zip.start_file(*name, opts).expect("start");
            zip.write_all(data).expect("write");
        }
        zip.finish().expect("finish");
    }
    buf.into_inner()
}

async fn assert_import_and_security(http: &reqwest::Client, server: &Server) {
    let zip_bytes = make_zip(&[
        ("openpose.png", &png([255, 0, 0])),
        ("depth_map.png", &png([100, 100, 100])),
        ("normal_map.png", &png([128, 128, 255])),
        ("preview.png", &png([200, 200, 200])),
    ]);
    let resp = http
        .post(server.url("/api/poses/import?name=Imported+Zip"))
        .header("content-type", "application/zip")
        .body(zip_bytes)
        .send()
        .await
        .expect("import zip");
    assert_eq!(resp.status(), 201, "valid zip import returns 201");
    let imported: Value = resp.json().await.expect("imported json");
    assert!(imported["openpose_image"].is_i64(), "openpose classified");
    assert!(imported["depth_image"].is_i64(), "depth classified");
    assert!(imported["normal_image"].is_i64(), "normal classified");
    assert!(imported["preview_image"].is_i64(), "preview classified");

    // Path traversal rejected
    let evil = make_zip(&[("../escape.png", &png([1, 2, 3]))]);
    let resp = http
        .post(server.url("/api/poses/import"))
        .header("content-type", "application/zip")
        .body(evil)
        .send()
        .await
        .expect("evil zip");
    assert_eq!(resp.status(), 400, "path traversal rejected");

    // Non-image entry rejected
    let non_img = make_zip(&[("notes.txt", b"hello")]);
    let resp = http
        .post(server.url("/api/poses/import"))
        .header("content-type", "application/zip")
        .body(non_img)
        .send()
        .await
        .expect("non-image zip");
    assert_eq!(resp.status(), 400, "non-image zip rejected");
}

async fn assert_multipart_import_and_dedup(http: &reqwest::Client, server: &Server) {
    // Multipart form upload with name, tags, and duplicate slots: only winning images persist
    // (no orphaned control_images for overwritten openpose or ignored second preview).
    let boundary = "----ImageDeskTestBoundary7357";
    let mut mp_body = Vec::new();
    let add_text = |buf: &mut Vec<u8>, field: &str, value: &str| {
        buf.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    };
    let add_file = |buf: &mut Vec<u8>, field: &str, filename: &str, bytes: &[u8]| {
        buf.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{filename}\"\r\n\
                 Content-Type: image/png\r\n\r\n"
            )
            .as_bytes(),
        );
        buf.extend_from_slice(bytes);
        buf.extend_from_slice(b"\r\n");
    };
    add_text(&mut mp_body, "name", "Multipart Pose");
    add_text(&mut mp_body, "tags", "standing, dynamic");
    add_file(
        &mut mp_body,
        "files",
        "openpose_old.png",
        &png([11, 22, 33]),
    );
    add_file(
        &mut mp_body,
        "files",
        "openpose_new.png",
        &png([44, 55, 66]),
    );
    add_file(
        &mut mp_body,
        "files",
        "preview_first.png",
        &png([77, 88, 99]),
    );
    add_file(
        &mut mp_body,
        "files",
        "preview_second.png",
        &png([111, 122, 133]),
    );
    mp_body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());

    let mp_resp = http
        .post(server.url("/api/poses/import"))
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(mp_body)
        .send()
        .await
        .expect("multipart import");
    assert_eq!(mp_resp.status(), 201, "multipart import returns 201");
    let mp_pose: Value = mp_resp.json().await.expect("multipart json");
    assert_eq!(
        mp_pose["name"], "Multipart Pose",
        "multipart name field kept"
    );
    assert_eq!(
        mp_pose["tags"], "standing, dynamic",
        "multipart tags field kept"
    );
    let op_id = mp_pose["openpose_image"]
        .as_i64()
        .expect("multipart openpose_image");
    let prev_id = mp_pose["preview_image"]
        .as_i64()
        .expect("multipart preview_image");
    assert_eq!(
        prev_id,
        op_id + 1,
        "only winning openpose and first preview were persisted (no intermediate orphan id)"
    );
    // The discarded images should not have been created after `prev_id` either.
    let next_resp = http
        .get(server.url(&format!("/api/control-images/{}", prev_id + 1)))
        .send()
        .await
        .expect("check no orphan");
    assert_eq!(
        next_resp.status(),
        404,
        "no orphaned control image exists after winning slots"
    );
}

async fn assert_auto_tags(http: &reqwest::Client, server: &Server, pose_id: i64) {
    // SDXL preview appends pose tags with deduplication (`standing` already present).
    let prev: Value = http
        .post(server.url("/api/prompts/preview"))
        .json(&json!({
            "model": "xl-one",
            "positive": "1girl, standing",
            "pose_id": pose_id
        }))
        .send()
        .await
        .expect("preview sdxl")
        .json()
        .await
        .expect("preview json");
    let sent = prev["positive"]["sent"].as_str().expect("sent");
    assert!(sent.contains("from below"), "pose tag appended: {sent}");
    assert_eq!(
        sent.matches("standing").count(),
        1,
        "duplicate tag removed: {sent}"
    );

    // apply_pose_tags: false suppresses pose tags.
    let prev_off: Value = http
        .post(server.url("/api/prompts/preview"))
        .json(&json!({
            "model": "xl-one",
            "positive": "1girl, standing",
            "pose_id": pose_id,
            "apply_pose_tags": false
        }))
        .send()
        .await
        .expect("preview off")
        .json()
        .await
        .expect("preview off json");
    let sent_off = prev_off["positive"]["sent"].as_str().expect("sent off");
    assert!(
        !sent_off.contains("from below"),
        "pose tag suppressed: {sent_off}"
    );

    // Non-SDXL model does not auto-append pose tags.
    let prev_anima: Value = http
        .post(server.url("/api/prompts/preview"))
        .json(&json!({
            "model": "anima-one",
            "positive": "1girl, standing",
            "pose_id": pose_id
        }))
        .send()
        .await
        .expect("preview anima")
        .json()
        .await
        .expect("preview anima json");
    let sent_anima = prev_anima["positive"]["sent"].as_str().expect("sent anima");
    assert!(
        !sent_anima.contains("from below"),
        "non-sdxl ignores pose tags: {sent_anima}"
    );

    // POST /api/gachas records merged positive_sent while preserving user positive.
    let gacha_resp = http
        .post(server.url("/api/gachas"))
        .json(&json!({
            "model": "xl-one",
            "positive": "1girl, standing",
            "count": 1,
            "seed": 7,
            "pose_id": pose_id
        }))
        .send()
        .await
        .expect("gacha");
    assert_eq!(gacha_resp.status(), 201, "gacha created");
    let gacha: Value = gacha_resp.json().await.expect("gacha json");
    assert_eq!(
        gacha["recipe"]["positive"], "1girl, standing",
        "user prompt kept"
    );
    let gacha_sent = gacha["recipe"]["sent"]["positive"]
        .as_str()
        .expect("gacha sent");
    assert!(
        gacha_sent.contains("from below"),
        "gacha sent includes pose tags: {gacha_sent}"
    );
}

async fn assert_missing_pose_404(http: &reqwest::Client, server: &Server) {
    // Missing pose_id is consistently rejected with 404 by both preview and gacha endpoints.
    let missing_preview = http
        .post(server.url("/api/prompts/preview"))
        .json(&json!({
            "model": "xl-one",
            "positive": "1girl",
            "pose_id": 999_999
        }))
        .send()
        .await
        .expect("missing pose preview");
    assert_eq!(
        missing_preview.status(),
        404,
        "prompts/preview returns 404 for nonexistent pose_id"
    );
    let missing_gacha = http
        .post(server.url("/api/gachas"))
        .json(&json!({
            "model": "xl-one",
            "positive": "1girl",
            "count": 1,
            "seed": 8,
            "pose_id": 999_999
        }))
        .send()
        .await
        .expect("missing pose gacha");
    assert_eq!(
        missing_gacha.status(),
        404,
        "gachas returns 404 for nonexistent pose_id"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn poses_crud_zip_import_and_sdxl_auto_tags_work() {
    let home = tempfile::tempdir().expect("tempdir");
    let painter = Painter::start(LISTS, false).await;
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
    let http = reqwest::Client::new();

    // Create a pose with auxiliary tags.
    let created_resp = http
        .post(server.url("/api/poses"))
        .json(&json!({
            "name": "見上げ立ち",
            "reading": "みあげたち",
            "tags": "standing, from below, full body",
            "pose_json": {
                "version": 1,
                "camera": { "position": [0, 1.0, 3.0], "target": [0, 1.0, 0], "fov": 45 },
                "actors": [{ "id": "a1", "rig": "mannequin", "root": { "position": [0,0,0], "rotation": [0,0,0,1] }, "bones": {} }]
            }
        }))
        .send()
        .await
        .expect("create pose");
    assert_eq!(created_resp.status(), 201);
    let created: Value = created_resp.json().await.expect("pose json");
    let pose_id = created["id"].as_i64().expect("pose id");

    // List & search.
    let listed: Value = http
        .get(server.url("/api/poses?q=みあげ"))
        .send()
        .await
        .expect("list poses")
        .json()
        .await
        .expect("list json");
    assert_eq!(listed["poses"].as_array().expect("poses").len(), 1);

    assert_import_and_security(&http, &server).await;
    assert_multipart_import_and_dedup(&http, &server).await;
    assert_auto_tags(&http, &server, pose_id).await;
    assert_missing_pose_404(&http, &server).await;

    // Update & delete.
    let patched: Value = http
        .patch(server.url(&format!("/api/poses/{pose_id}")))
        .json(&json!({"tags": "standing, dynamic angle"}))
        .send()
        .await
        .expect("patch pose")
        .json()
        .await
        .expect("patch json");
    assert_eq!(patched["tags"], "standing, dynamic angle");

    let del = http
        .delete(server.url(&format!("/api/poses/{pose_id}")))
        .send()
        .await
        .expect("delete pose");
    assert_eq!(del.status(), 204);
    for prompt_id in painter.prompts() {
        let graph = painter.graph(&prompt_id);
        assert!(graph.is_object(), "queued graph is JSON object");
    }
}
