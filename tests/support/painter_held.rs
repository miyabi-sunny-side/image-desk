//! Letting the prompts the stand-in for ComfyUI holds through, and having some of them fail.
use crate::painter::Painter;

impl Painter {
    /// Lets `n` more prompts be made while it is held.
    pub fn let_through(&self, n: usize) {
        self.world().passes += n;
    }

    /// Has the prompts of `seed` fail.
    pub fn fail(&self, seed: u64) {
        self.world().failing.insert(seed);
    }
}
