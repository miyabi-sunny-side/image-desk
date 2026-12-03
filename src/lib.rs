pub mod cli;
pub mod config;
pub mod db;
pub mod paths;
pub mod switches;

use axum::{
    Json, Router,
    extract::State,
    http::{StatusCode, Uri, header},
    response::{IntoResponse, Response},
    routing::get,
};
use serde::Serialize;
use tower_http::trace::TraceLayer;

use switches::Switches;

static UI: include_dir::Dir<'_> = include_dir::include_dir!("$CARGO_MANIFEST_DIR/client/dist");

/// What the page is told of the desk that answers.
#[derive(Serialize)]
struct Info {
    version: &'static str,
    #[serde(flatten)]
    switches: Switches,
}

pub fn app(switches: Switches) -> Router {
    let api = Router::new()
        .route("/info", get(info))
        .fallback(api_not_found);

    Router::new()
        .route("/healthz", get(healthz))
        .route("/api", axum::routing::any(api_not_found))
        .route("/api/", axum::routing::any(api_not_found))
        .nest("/api", api)
        .fallback_service(get(ui))
        .layer(TraceLayer::new_for_http())
        .with_state(switches)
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

async fn info(State(switches): State<Switches>) -> Json<Info> {
    Json(Info {
        version: env!("CARGO_PKG_VERSION"),
        switches,
    })
}

async fn api_not_found() -> impl IntoResponse {
    (StatusCode::NOT_FOUND, "API route not found\n")
}

#[cfg(test)]
mod tests {
    use axum::{
        body::{Body, to_bytes},
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;

    use super::{Switches, app};

    async fn get(uri: &str) -> axum::response::Response {
        app(Switches::default())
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
        let response = app(Switches::default())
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
            let response = app(switches)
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
                format!(r#"{{"version":"{}",{json}}}"#, env!("CARGO_PKG_VERSION"))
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
