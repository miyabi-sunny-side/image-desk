//! What a test does with the stand-in for ComfyUI beyond letting its prompts through: holds and
//! releases it, has it forget its prompts or go down, and reads what it was asked and made.
use serde_json::Value;
use std::time::Duration;

use crate::painter::{Asked, Painter};

impl Painter {
    /// Makes every prompt as soon as it is its turn from now on.
    pub fn release(&self) {
        self.world().held = false;
    }

    /// Has the prompt being made wait to be let through from now on.
    pub fn hold(&self) {
        let mut world = self.world();
        world.held = true;
        world.passes = 0;
    }

    /// Forgets every prompt, as a ComfyUI that was started again.
    pub fn forget(&self) {
        let mut world = self.world();
        world.pending.clear();
        world.running = None;
        world.history.clear();
    }

    /// Answers nothing but 503 while `down`.
    pub fn down(&self, down: bool) {
        self.world().down = down;
    }

    /// What it was asked, in order.
    pub fn asked(&self) -> Vec<Asked> {
        self.world().asked.clone()
    }

    /// The prompt ids of the graphs it was given, in order.
    pub fn prompts(&self) -> Vec<String> {
        self.asked()
            .into_iter()
            .filter_map(|asked| match asked {
                Asked::Prompt(id) => Some(id),
                _ => None,
            })
            .collect()
    }

    /// The graph it was given under prompt `id`.
    pub fn graph(&self, id: &str) -> Value {
        self.world().graphs.get(id).cloned().expect("such a prompt")
    }

    /// The prompt being made.
    pub fn running(&self) -> Option<String> {
        self.world().running.clone()
    }

    /// The picture it made for prompt `id`.
    pub fn picture(&self, id: &str) -> Option<Vec<u8>> {
        let world = self.world();
        let name = world.history.get(id)?["outputs"]["picture"]["images"][0]["filename"]
            .as_str()?
            .to_owned();
        world.pictures.get(&name).cloned()
    }

    /// The most of the prompts it was given that it held at once.
    pub fn most_at_once(&self) -> usize {
        self.world().most_at_once
    }

    /// Waits until `holds` of it, at most ten seconds.
    pub async fn until(&self, what: &str, holds: impl Fn(&Self) -> bool) {
        for _ in 0..1000 {
            if holds(self) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!(
            "the stand-in never came to: {what}; it was asked {:?}",
            self.asked()
        );
    }
}
