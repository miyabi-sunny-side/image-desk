pub mod album;
mod album_routes;
mod api;
pub mod catalog;
pub mod cli;
pub mod comfyui;
pub mod config;
pub mod convert;
pub mod db;
pub mod fetch;
mod flow_routes;
pub mod flows;
pub mod graph;
pub mod guard;
pub mod history;
pub mod hold;
pub mod inbox;
mod inbox_routes;
pub mod jobs;
pub mod loras;
pub mod mcp;
pub mod models;
pub mod models3d;
mod models3d_routes;
pub mod multipart;
pub mod orders;
pub mod picture;
mod pose_routes;
pub mod poses;
pub mod prompt;
pub mod queue;
pub mod store;
pub mod switches;
pub mod tags;
pub mod templates;
mod turnaround_routes;
pub mod turnarounds;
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
    /// The models offered, read from the catalogs the settings name.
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
    /// The names the desk is opened by, but the IP addresses: see [`guard`].
    pub names: guard::Names,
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
    let guard = guard::Guard::new(desk.names.clone());
    let api = Router::new()
        .route("/info", get(info))
        .route("/models", get(models))
        .merge(api::routes())
        .merge(pose_routes::routes())
        .merge(turnaround_routes::routes())
        .merge(models3d_routes::routes())
        .merge(flow_routes::routes())
        .merge(album_routes::routes())
        .merge(inbox_routes::routes())
        .merge(tags::routes::routes())
        .merge(loras::routes::routes())
        .fallback(api_not_found);

    Router::new()
        .route("/healthz", get(healthz))
        .route("/api", axum::routing::any(api_not_found))
        .route("/api/", axum::routing::any(api_not_found))
        .nest("/api", api)
        .merge(mcp::endpoint(&desk))
        .fallback_service(get(ui))
        .layer(axum::middleware::from_fn_with_state(guard, guard::guard))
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
    // each kind of tool of the catalogs asked once
    let mut kinds: Vec<(image_desk_catalog::ToolKind, bool)> = Vec::new();
    for kind in desk.catalog.tools.iter().map(|tool| tool.kind) {
        if !kinds.iter().any(|(known, _)| *known == kind) {
            let has = desk
                .comfyui
                .has_nodes(comfyui::tool_nodes(kind))
                .await
                .unwrap_or(false);
            kinds.push((kind, has));
        }
    }
    let has_ideogram46 = desk
        .catalog
        .models
        .iter()
        .any(|model| model.family == image_desk_catalog::Family::Ideogram46);
    let ideogram46 = if has_ideogram46 && installed.is_ok() {
        desk.comfyui.ideogram46_support().await.unwrap_or_default()
    } else {
        comfyui::Ideogram46Support::default()
    };
    let nodes = |kind| kinds.contains(&(kind, true));
    Json(models::answer(
        &desk.catalog,
        &installed,
        inpaint,
        ideogram46,
        &nodes,
    ))
    .into_response()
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
            names: crate::guard::Names::new(Some("agent-hub"), &[]),
        }
    }

    /// What the desk answers to `method` at `uri` with the `headers` given.
    async fn ask(method: &str, uri: &str, headers: &[(&str, &str)]) -> axum::response::Response {
        let mut request = Request::builder().method(method).uri(uri);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        app(desk(Switches::default()))
            .oneshot(request.body(Body::empty()).unwrap())
            .await
            .unwrap()
    }

    async fn get(uri: &str) -> axum::response::Response {
        ask("GET", uri, &[("host", "127.0.0.1:5020")]).await
    }

    async fn said(response: axum::response::Response) -> String {
        String::from_utf8(
            to_bytes(response.into_body(), usize::MAX)
                .await
                .unwrap()
                .to_vec(),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn the_desk_answers_the_names_it_is_opened_by_alone() {
        for host in [
            "127.0.0.1:5020",
            "192.168.1.20:5020",
            "[::1]:5020",
            "localhost:5020",
            "agent-hub:5020",
            "Agent-Hub.local",
        ] {
            let response = ask("GET", "/api/info", &[("host", host)]).await;
            assert_eq!(response.status(), StatusCode::OK, "{host}");
        }
        let refused = ask(
            "GET",
            "/api/info",
            &[("host", "rebind.attacker.example:5020")],
        )
        .await;
        assert_eq!(refused.status(), StatusCode::FORBIDDEN);
        let why = said(refused).await;
        assert!(
            why.contains("rebind.attacker.example") && why.contains("hosts"),
            "{why}"
        );
        let page = ask("GET", "/", &[("host", "rebind.attacker.example:5020")]).await;
        assert_eq!(page.status(), StatusCode::FORBIDDEN);
        assert!(
            !said(page).await.contains("<!doctype html>"),
            "not the page"
        );
        assert_eq!(
            ask("GET", "/api/info", &[]).await.status(),
            StatusCode::BAD_REQUEST,
            "no host"
        );
        assert_eq!(
            ask("GET", "/api/info", &[("host", "a b")]).await.status(),
            StatusCode::BAD_REQUEST
        );
        // whoever asks is told whether it runs
        assert_eq!(
            ask("GET", "/healthz", &[("host", "anything.example")])
                .await
                .status(),
            StatusCode::OK
        );
    }

    #[tokio::test]
    async fn a_change_from_a_page_of_another_site_is_refused_and_one_of_the_desk_goes_through() {
        let host = ("host", "agent-hub:5020");
        let refused = ask(
            "POST",
            "/api/tags/dictionary/cancel",
            &[host, ("origin", "http://evil.example")],
        )
        .await;
        assert_eq!(refused.status(), StatusCode::FORBIDDEN);
        assert!(said(refused).await.contains("evil.example"));
        let refused = ask(
            "DELETE",
            "/api/civitai/key",
            &[host, ("sec-fetch-site", "cross-site")],
        )
        .await;
        assert_eq!(refused.status(), StatusCode::FORBIDDEN);
        for headers in [
            vec![
                host,
                ("origin", "http://agent-hub:5020"),
                ("sec-fetch-site", "same-origin"),
            ],
            vec![host],
        ] {
            let response = ask("POST", "/api/tags/dictionary/cancel", &headers).await;
            assert_eq!(response.status(), StatusCode::OK, "{headers:?}");
        }
    }

    #[tokio::test]
    async fn nothing_the_desk_answers_is_shown_in_a_frame_of_another_page() {
        for response in [
            get("/").await,
            get("/api/info").await,
            ask("GET", "/api/info", &[("host", "evil.example")]).await,
        ] {
            assert_eq!(response.headers()["x-frame-options"], "DENY");
            assert_eq!(
                response.headers()["content-security-policy"],
                "frame-ancestors 'none'"
            );
        }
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
            ("href=\"", ".svg", "image/svg+xml"),
            ("href=\"", ".png", "image/png"),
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
                    .header("host", "127.0.0.1:5020")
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
            (Switches::default(), r#""restricted_categories":false"#),
            (
                Switches {
                    restricted_categories: true,
                },
                r#""restricted_categories":true"#,
            ),
        ] {
            let response = app(desk(switches))
                .oneshot(
                    Request::builder()
                        .uri("/api/info")
                        .header("host", "127.0.0.1:5020")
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
