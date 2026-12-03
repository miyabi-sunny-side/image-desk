//! A stand-in for ComfyUI, on a port of its own: `GET /object_info/{node}` lists the files it
//! was given for each loader, as ComfyUI does, and any other path answers the text it was
//! given for that path (a catalog the settings add by its address).
use axum::{
    Json, Router,
    extract::{Path, State},
    http::{StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::get,
};
use serde_json::{Value, json};
use std::{collections::HashMap, sync::Arc};
use tokio::net::TcpListener;

/// The files of a loader: its node, its input, and the names it lists.
pub type Listed = (&'static str, &'static str, &'static [&'static str]);

#[derive(Default)]
struct Given {
    lists: Vec<Listed>,
    texts: HashMap<String, String>,
}

/// Serves `lists` and the `texts` by their paths until the runtime ends, at the address it
/// answers with.
pub async fn start(lists: &[Listed], texts: &[(&str, String)]) -> String {
    let given = Arc::new(Given {
        lists: lists.to_vec(),
        texts: texts
            .iter()
            .map(|(path, text)| ((*path).to_owned(), text.clone()))
            .collect(),
    });
    let app = Router::new()
        .route("/object_info/{node}", get(object_info))
        .fallback(text)
        .with_state(given);
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("a port for the stand-in");
    let address = listener.local_addr().expect("the stand-in has an address");
    tokio::spawn(async move { axum::serve(listener, app).await });
    format!("http://{address}")
}

/// What ComfyUI answers of a node: its list inputs, in the form of the newer versions; `{}`
/// for a node that is not there.
async fn object_info(State(given): State<Arc<Given>>, Path(node): Path<String>) -> Json<Value> {
    let mut required = serde_json::Map::new();
    for (of, input, names) in &given.lists {
        if *of == node {
            required.insert((*input).to_owned(), json!(["COMBO", {"options": names}]));
        }
    }
    if required.is_empty() {
        return Json(json!({}));
    }
    Json(json!({ node: {"input": {"required": required}} }))
}

async fn text(State(given): State<Arc<Given>>, uri: Uri) -> Response {
    match given.texts.get(uri.path()) {
        Some(text) => text.clone().into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}
