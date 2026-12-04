//! The graphs the stand-in for ComfyUI was given.
use serde_json::Value;

use crate::painter::{Asked, Painter};

impl Painter {
    /// The prompt ids of the graphs it was given, in order.
    pub fn prompts(&self) -> Vec<String> {
        self.world()
            .asked
            .iter()
            .filter_map(|asked| match asked {
                Asked::Prompt(id) => Some(id.clone()),
                _ => None,
            })
            .collect()
    }

    /// The graph it was given under prompt `id`.
    pub fn graph(&self, id: &str) -> Value {
        self.world().graphs.get(id).cloned().expect("such a prompt")
    }
}
