//! What a test does with the stand-in for ComfyUI beyond letting its prompts through: holds and
//! releases it, has it forget its prompts or go down, and reads what it was asked and made.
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

    /// The prompt being made.
    pub fn running(&self) -> Option<String> {
        self.world().running.clone()
    }

    /// The picture it made for prompt `id`.
    pub fn picture(&self, id: &str) -> Option<Vec<u8>> {
        let world = self.world();
        let name = world.made.get(id)?;
        world.pictures.get(name).cloned()
    }

    /// Whether its history holds prompt `id`.
    pub fn remembers(&self, id: &str) -> bool {
        self.world().history.contains_key(id)
    }

    /// The prompts taken out of its history, in order.
    pub fn forgotten(&self) -> Vec<String> {
        self.world().forgotten.clone()
    }

    /// The most of the prompts it was given that it held at once.
    pub fn most_at_once(&self) -> usize {
        self.world().most_at_once
    }

    /// Waits until `holds` of it, [`crate::server::PATIENCE`] at most.
    pub async fn until(&self, what: &str, holds: impl Fn(&Self) -> bool) {
        let deadline = std::time::Instant::now() + crate::server::PATIENCE;
        while std::time::Instant::now() < deadline {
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
