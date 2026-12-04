mod api;
pub mod catalog;
pub mod cli;
pub mod comfyui;
pub mod config;
pub mod convert;
pub mod db;
pub mod fetch;
pub mod graph;
pub mod history;
pub mod jobs;
pub mod loras;
pub mod models;
pub mod multipart;
pub mod orders;
pub mod picture;
pub mod prompt;
pub mod queue;
pub mod store;
pub mod switches;
pub mod tags;
pub mod video_desk;
pub mod worker;

use axum::{
    Json, Router,
    extract::State,
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::get,
};
use image_desk_catalog::Catalog;
use serde::Serialize;
use std::sync::Arc;
use tower_http::trace::TraceLayer;

use comfyui::ComfyUi;
use jobs::Jobs;
use loras::Loras;
use switches::Switches;
use tags::Tags;

static UI: include_dir::Dir<'_> = include_dir::include_dir!("$CARGO_MANIFEST_DIR/client/dist");

/// What the routes of the desk share.
#[derive(Debug, Clone)]
pub struct Desk {
    pub switches: Switches,
    /// The models offered: the built-in catalog and those the settings add.
    pub catalog: Arc<Catalog>,
    /// The ComfyUI the models are drawn with.
    pub comfyui: ComfyUi,
    /// The gachas, the finished pictures and the jobs that draw them.
    pub jobs: Jobs,
    /// The tag dictionary and the user's overrides of it.
    pub tags: Tags,
    /// The LoRAs the user installs from Civitai.
    pub loras: Loras,
    /// The LLM that converts prompts, when the settings name one.
    pub converter: Option<convert::Converter>,
    /// The video-desk pictures are handed on to, when the environment gives its address.
    pub video_desk: Option<video_desk::VideoDesk>,
}

/// What the page is told of the desk that answers.
#[derive(Serialize)]
struct Info {
    version: &'static str,
    #[serde(flatten)]
    switches: Switches,
    /// Whether the settings name an LLM that converts prompts.
    llm: bool,
}

pub fn app(desk: Desk) -> Router {
    let api = Router::new()
        .route("/info", get(info))
        .route("/models", get(models))
        .merge(api::routes())
        .merge(tags::routes::routes())
        .merge(loras::routes::routes())
        .merge(video_desk::routes())
        .fallback(api_not_found);

    Router::new()
        .route("/healthz", get(healthz))
        .route("/api", axum::routing::any(api_not_found))
        .route("/api/", axum::routing::any(api_not_found))
        .nest("/api", api)
        .fallback_service(get(ui))
        .layer(TraceLayer::new_for_http())
        .with_state(desk)
}

async fn ui(uri: Uri) -> Response {
    let file = UI
        .get_file(uri.path().trim_start_matches('/'))
        .unwrap_or_else(|| {
            UI.get_file("index.html")
                .expect("build requires index.html")
        });
    let content_type = mime_guess::from_path(file.path()).first_or_octet_stream();
    (
        [(header::CONTENT_TYPE, content_type.as_ref())],
        file.contents(),
    )
        .into_response()
}

async fn healthz() -> &'static str {
    "ok\n"
}

async fn info(State(desk): State<Desk>) -> Json<Info> {
    Json(Info {
        version: env!("CARGO_PKG_VERSION"),
        switches: desk.switches,
        llm: desk.converter.is_some(),
    })
}

/// The models of the catalogs, each told whether ComfyUI has the files it cannot do without.
async fn models(State(desk): State<Desk>) -> Response {
    let installed = desk
        .comfyui
        .installed(desk.catalog.files.keys().map(String::as_str))
        .await;
    if let Err(error) = &installed {
        tracing::warn!(%error, "ComfyUI did not tell its model files");
    }
    let inpaint = desk
        .comfyui
        .has_nodes(&comfyui::INPAINT_NODES)
        .await
        .unwrap_or(false);
    Json(models::answer(&desk.catalog, &installed, inpaint)).into_response()
}

async fn api_not_found() -> impl IntoResponse {
    (StatusCode::NOT_FOUND, "API route not found\n")
}

/// `error` with the errors that caused it, outermost first.
pub(crate) fn whole(error: &dyn std::error::Error) -> String {
    let mut told = error.to_string();
    let mut last = told.clone();
    let mut cause = error.source();
    while let Some(error) = cause {
        let said = error.to_string();
        // some layers repeat what the one they wrap says
        if said != last {
            told = format!("{told}: {said}");
        }
        last = said;
        cause = error.source();
    }
    told
}

#[cfg(test)]
mod tests {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;

    use super::{ComfyUi, Desk, Jobs, Loras, Switches, Tags, app};

    /// The desk of `switches`, offering no models and keeping no pictures.
    fn desk(switches: Switches) -> Desk {
        Desk {
            switches,
            catalog: std::sync::Arc::default(),
            comfyui: ComfyUi::new("http://127.0.0.1:8188", reqwest::Client::new()),
            jobs: Jobs::new(crate::db::memory(), std::path::Path::new("pictures")).unwrap(),
            tags: Tags::new(
                crate::db::memory(),
                std::path::Path::new("state"),
                crate::tags::pins::parse(crate::tags::pins::BUILT_IN).unwrap(),
                switches.restricted_categories,
            )
            .unwrap(),
            loras: Loras::new(crate::db::memory(), None, switches.restricted_categories).unwrap(),
            converter: None,
            video_desk: None,
        }
    }

    async fn get(uri: &str) -> axum::response::Response {
        app(desk(Switches::default()))
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap()
    }

    #[tokio::test]
    async fn ui_is_available_without_a_static_directory() {
        let response = get("/").await;
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert!(body.starts_with(b"<!doctype html>"));
        assert!(std::str::from_utf8(&body).unwrap().contains("/assets/"));
    }

    #[tokio::test]
    async fn compiled_assets_are_served_with_their_content_types() {
        let response = get("/").await;
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let html = std::str::from_utf8(&body).unwrap();
        for (attribute, extension, content_type) in [
            ("src=\"", ".js", "text/javascript"),
            ("href=\"", ".css", "text/css"),
        ] {
            let asset = html
                .split(attribute)
                .skip(1)
                .filter_map(|part| part.split('"').next())
                .find(|path| path.ends_with(extension))
                .expect("compiled HTML references its asset");
            let response = get(asset).await;
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(response.headers()["content-type"], content_type);
            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            assert!(!body.is_empty());
            assert!(!body.starts_with(b"<!doctype html>"));
        }
    }

    #[tokio::test]
    async fn ui_rejects_mutating_requests() {
        let response = app(desk(Switches::default()))
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/gacha")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    }

    /// An error said as `.0`, caused by `.1`.
    #[derive(Debug)]
    struct Said(&'static str, Option<Box<Said>>);

    impl std::fmt::Display for Said {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.0)
        }
    }

    impl std::error::Error for Said {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            self.1.as_deref().map(|cause| cause as _)
        }
    }

    #[test]
    fn an_error_is_told_with_its_causes_once_each() {
        let said = |text, cause| Said(text, cause).into();
        let error = Said(
            "error sending request",
            Some(said(
                "client error (Connect)",
                Some(said(
                    "tcp connect error",
                    Some(said(
                        "tcp connect error",
                        Some(said("Connection refused", None)),
                    )),
                )),
            )),
        );
        assert_eq!(
            super::whole(&error),
            "error sending request: client error (Connect): tcp connect error: Connection refused"
        );
        assert_eq!(super::whole(&Said("alone", None)), "alone");
    }

    #[tokio::test]
    async fn liveness_is_lightweight_plain_text() {
        let response = get("/healthz").await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            to_bytes(response.into_body(), usize::MAX).await.unwrap(),
            "ok\n"
        );
    }

    #[tokio::test]
    async fn info_tells_the_version_and_the_switches_of_the_run() {
        for (switches, json) in [
            (
                Switches::default(),
                r#""video_desk":false,"restricted_categories":false"#,
            ),
            (
                Switches {
                    video_desk: true,
                    restricted_categories: false,
                },
                r#""video_desk":true,"restricted_categories":false"#,
            ),
            (
                Switches {
                    video_desk: false,
                    restricted_categories: true,
                },
                r#""video_desk":false,"restricted_categories":true"#,
            ),
        ] {
            let response = app(desk(switches))
                .oneshot(
                    Request::builder()
                        .uri("/api/info")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            assert_eq!(response.headers()["content-type"], "application/json");
            let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
            assert_eq!(
                std::str::from_utf8(&body).unwrap(),
                format!(
                    r#"{{"version":"{}",{json},"llm":false}}"#,
                    env!("CARGO_PKG_VERSION")
                )
            );
        }
    }

    #[tokio::test]
    async fn unknown_api_routes_do_not_fall_back_to_the_spa() {
        for uri in ["/api", "/api/", "/api/missing"] {
            let response = get(uri).await;

            assert_eq!(response.status(), StatusCode::NOT_FOUND);
        }
    }

    #[tokio::test]
    async fn unknown_client_routes_return_the_spa_with_success() {
        let response = get("/gacha/42").await;

        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers().get("content-type").unwrap(), "text/html");
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert!(body.starts_with(b"<!doctype html>"));
    }
}
