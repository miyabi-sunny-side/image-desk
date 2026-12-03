//! What ComfyUI answers of a loader node (`GET /object_info/{node}`): the files it lists for
//! its list input, in the form of the newer versions.
use serde_json::{Value, json};

/// The files of a loader: its node, its input, and the names it lists.
pub type Listed = (&'static str, &'static str, &'static [&'static str]);

/// The answer of ComfyUI that has the files of `lists` to `GET /object_info/{node}`: `{}` for a
/// node that is not there.
pub fn object_info(lists: &[Listed], node: &str) -> Value {
    let mut required = serde_json::Map::new();
    for (of, input, names) in lists {
        if *of == node {
            required.insert((*input).to_owned(), json!(["COMBO", {"options": names}]));
        }
    }
    if required.is_empty() {
        return json!({});
    }
    json!({ node: {"input": {"required": required}} })
}
