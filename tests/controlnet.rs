//! Integration tests for SDXL `ControlNet`: catalog listing, `/api/control-images` deduplication,
//! `POST /api/gachas` validation, `POST /api/finals` inheritance, and `ComfyUI` graph execution.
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
  checkpoints/xl-one.safetensors: {model}
  diffusion_models/anima-one.safetensors: {model}
  text_encoders/te.safetensors: {te}
  vae/vae.safetensors: {vae}
  controlnet/union-promax.safetensors: {cn}
  controlnet/noobai-depth.safetensors: {cn}
  controlnet/missing-pose.safetensors: {cn}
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
controlnets:
  - id: sdxl-union
    family: sdxl
    name: SDXL Union ProMax
    kind:
      type: union
      types: [openpose, depth, normal]
    files: [{{path: controlnet/union-promax.safetensors}}]
  - id: noobai-depth
    family: sdxl
    name: NoobAI Depth
    kind:
      type: single
      mode: depth
    files: [{{path: controlnet/noobai-depth.safetensors}}]
  - id: missing-pose
    family: sdxl
    name: Missing Pose
    kind:
      type: single
      mode: openpose
    files: [{{path: controlnet/missing-pose.safetensors}}]
",
        model = file("model"),
        te = file("text_encoder"),
        vae = file("vae"),
        cn = file("controlnet"),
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
    (
        "ControlNetLoader",
        "control_net_name",
        &["union-promax.safetensors", "noobai-depth.safetensors"],
    ),
];

fn png(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("header");
    let pixels: Vec<u8> = (0..width * height).flat_map(|_| rgb).collect();
    writer.write_image_data(&pixels).expect("pixels");
    writer.finish().expect("png");
    out
}

fn slot(cn: &str, mode: &str, img: i64, s: f64, sp: f64, ep: f64) -> Value {
    json!({
        "controlnet": cn,
        "mode": mode,
        "image_id": img,
        "strength": s,
        "start_percent": sp,
        "end_percent": ep
    })
}

async fn wait_gacha_done(http: &reqwest::Client, server: &Server, id: i64) -> Value {
    for _ in 0..200 {
        let view: Value = http
            .get(server.url(&format!("/api/gachas/{id}")))
            .send()
            .await
            .expect("gacha request")
            .json()
            .await
            .expect("gacha json");
        if view["candidates"]
            .as_array()
            .expect("candidates")
            .iter()
            .all(|c| c["state"] == "done" || c["state"] == "failed")
        {
            return view;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("gacha {id} did not finish");
}

async fn wait_final_done(http: &reqwest::Client, server: &Server, id: i64) -> Value {
    for _ in 0..200 {
        let view: Value = http
            .get(server.url(&format!("/api/finals/{id}")))
            .send()
            .await
            .expect("final request")
            .json()
            .await
            .expect("final json");
        if view["state"] == "done" || view["state"] == "failed" {
            return view;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    panic!("final {id} did not finish");
}

async fn upload_control_images(http: &reqwest::Client, server: &Server) -> (i64, i64) {
    let pose_png = png(64, 64, [255, 0, 0]);
    let depth_png = png(64, 64, [128, 128, 128]);
    let first: Value = http
        .post(server.url("/api/control-images"))
        .header("content-type", "image/png")
        .body(pose_png.clone())
        .send()
        .await
        .expect("upload 1")
        .json()
        .await
        .expect("upload 1 json");
    let second: Value = http
        .post(server.url("/api/control-images"))
        .header("content-type", "image/png")
        .body(pose_png)
        .send()
        .await
        .expect("upload 2")
        .json()
        .await
        .expect("upload 2 json");
    assert_eq!(first["id"], second["id"], "same image deduplicates");
    assert_eq!(first["width"], 64, "control image width");
    assert_eq!(first["height"], 64, "control image height");
    let pose_id = first["id"].as_i64().expect("pose id");
    assert_eq!(
        first["url"],
        format!("/api/control-images/{pose_id}"),
        "control image url"
    );

    let fetched = http
        .get(server.url(&format!("/api/control-images/{pose_id}")))
        .send()
        .await
        .expect("fetch control image");
    assert_eq!(fetched.status(), 200, "control image GET status");
    assert_eq!(
        fetched.headers()["content-type"],
        "image/png",
        "control image content-type"
    );
    assert!(
        fetched
            .bytes()
            .await
            .expect("png bytes")
            .starts_with(b"\x89PNG"),
        "control image is PNG"
    );

    let depth: Value = http
        .post(server.url("/api/control-images"))
        .header("content-type", "image/png")
        .body(depth_png)
        .send()
        .await
        .expect("upload depth")
        .json()
        .await
        .expect("upload depth json");
    let depth_id = depth["id"].as_i64().expect("depth id");
    assert_ne!(pose_id, depth_id, "distinct images get distinct ids");
    (pose_id, depth_id)
}

async fn assert_validation_refusals(
    http: &reqwest::Client,
    server: &Server,
    pose_id: i64,
    depth_id: i64,
) {
    for bad in [
        json!({"model": "anima-one", "positive": "sky", "count": 1, "controlnets": [slot("sdxl-union", "openpose", pose_id, 0.9, 0.0, 0.8)]}),
        json!({"model": "xl-one", "positive": "sky", "count": 1, "controlnets": [slot("sdxl-union", "openpose", pose_id, 2.5, 0.0, 0.8)]}),
        json!({"model": "xl-one", "positive": "sky", "count": 1, "controlnets": [slot("sdxl-union", "openpose", pose_id, 0.9, 0.8, 0.8)]}),
        json!({"model": "xl-one", "positive": "sky", "count": 1, "controlnets": [slot("noobai-depth", "openpose", pose_id, 0.9, 0.0, 0.8)]}),
        json!({"model": "xl-one", "positive": "sky", "count": 1, "controlnets": [slot("missing-pose", "openpose", pose_id, 0.9, 0.0, 0.8)]}),
        json!({"model": "xl-one", "positive": "sky", "count": 1, "controlnets": [
            slot("sdxl-union", "openpose", pose_id, 0.9, 0.0, 0.8),
            slot("sdxl-union", "depth", depth_id, 0.65, 0.0, 0.8),
            slot("sdxl-union", "normal", depth_id, 0.5, 0.0, 0.8),
            slot("noobai-depth", "depth", depth_id, 0.5, 0.0, 0.8),
            slot("noobai-depth", "depth", depth_id, 0.5, 0.0, 0.8)
        ]}),
    ] {
        let resp = http
            .post(server.url("/api/gachas"))
            .json(&bad)
            .send()
            .await
            .expect("bad gacha");
        assert_eq!(
            resp.status(),
            400,
            "{bad}: {}",
            resp.text().await.expect("body")
        );
    }
    let missing_img = http
        .post(server.url("/api/gachas"))
        .json(&json!({"model": "xl-one", "positive": "sky", "count": 1, "controlnets": [slot("sdxl-union", "openpose", 999_999, 0.9, 0.0, 0.8)]}))
        .send()
        .await
        .expect("missing img");
    assert_eq!(
        missing_img.status(),
        404,
        "missing control image returns 404"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn control_images_deduplicate_gacha_validates_and_finals_inherit_controlnets() {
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

    let models: Value = http
        .get(server.url("/api/models"))
        .send()
        .await
        .expect("models")
        .json()
        .await
        .expect("models json");
    let cns = models["controlnets"].as_array().expect("controlnets");
    assert_eq!(cns.len(), 3);
    assert_eq!(
        (&cns[0]["id"], &cns[0]["kind"], &cns[0]["available"]),
        (&json!("sdxl-union"), &json!("union"), &json!(true))
    );
    assert_eq!(
        (&cns[1]["id"], &cns[1]["kind"], &cns[1]["available"]),
        (&json!("noobai-depth"), &json!("single"), &json!(true))
    );
    assert_eq!(
        (&cns[2]["id"], &cns[2]["available"]),
        (&json!("missing-pose"), &json!(false))
    );

    let (pose_id, depth_id) = upload_control_images(&http, &server).await;
    assert_validation_refusals(&http, &server, pose_id, depth_id).await;

    let gacha_resp = http
        .post(server.url("/api/gachas"))
        .json(&json!({
            "model": "xl-one",
            "positive": "1girl, standing",
            "count": 1,
            "seed": 42,
            "controlnets": [
                slot("sdxl-union", "openpose", pose_id, 0.9, 0.0, 0.8),
                slot("noobai-depth", "depth", depth_id, 0.65, 0.05, 0.75)
            ]
        }))
        .send()
        .await
        .expect("create gacha");
    assert_eq!(gacha_resp.status(), 201);
    let gacha: Value = gacha_resp.json().await.expect("gacha json");
    assert_eq!(
        gacha["recipe"]["controlnets"]
            .as_array()
            .expect("slots")
            .len(),
        2
    );
    let done_gacha = wait_gacha_done(&http, &server, gacha["id"].as_i64().expect("id")).await;
    let cand_id = done_gacha["candidates"][0]["id"].as_i64().expect("cand id");
    assert_eq!(done_gacha["candidates"][0]["state"], "done");

    let draft_graph = painter.graph(painter.prompts().last().expect("draft prompt"));
    assert_eq!(draft_graph["cn-type-1"]["inputs"]["type"], "openpose");
    assert!(draft_graph.get("cn-type-2").is_none());
    assert_eq!(
        draft_graph["guider"]["inputs"]["positive"],
        json!(["cn-apply-2", 0])
    );

    let final_resp = http
        .post(server.url("/api/finals"))
        .json(&json!({"candidate": cand_id}))
        .send()
        .await
        .expect("create final");
    assert_eq!(final_resp.status(), 201);
    let final_view: Value = final_resp.json().await.expect("final json");
    assert_eq!(
        final_view["recipe"]["controlnets"],
        gacha["recipe"]["controlnets"]
    );
    let done_final = wait_final_done(&http, &server, final_view["id"].as_i64().expect("fid")).await;
    assert_eq!(done_final["state"], "done");

    let final_graph = painter.graph(painter.prompts().last().expect("final prompt"));
    assert_eq!(final_graph["cn-type-1"]["inputs"]["type"], "openpose");
    assert_eq!(
        final_graph["guider"]["inputs"]["positive"],
        json!(["cn-apply-2", 0])
    );
}
