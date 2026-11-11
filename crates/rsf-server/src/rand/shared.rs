//! Lockstep's one `UnityEngine.Random` stream (`+rsf.lockstep`): `Random.InitState(seed)` at
//! the start frame, as tools/tap's RSF_DETERMINISM, and every unpinned draw from it — vanilla's
//! draw order is then ours' to match (`replay randdiff <det run> …`).
//!
//! With `+rsf.detfill <det run>` each draw first takes the state vanilla had before its draw of
//! the same key in the same frame (`determinism::census`), skipping vanilla's draws in between:
//! the systems ours lacks then cost nothing downstream, and every ported draw is vanilla's
//! number. A draw vanilla doesn't make that frame keeps the stream as it is.

use bevy_ecs::prelude::*;

use super::UnityRandom;
use crate::determinism::census::Draw;
use crate::sim::SimTime;

#[derive(Resource, Debug)]
pub struct Shared {
    pub g: UnityRandom,
    /// Ours' frame that is vanilla's start frame (census frame 0).
    pub start: u64,
    fill: Vec<Draw>,
    next: usize,
    /// Draws the census had no match for (frame, key), the first few.
    pub unmatched: Vec<(i64, String)>,
}

impl Shared {
    pub fn new(seed: i32, start: u64, fill: Vec<Draw>) -> Self {
        Self { g: UnityRandom::init_state(seed), start, fill, next: 0, unmatched: Vec::new() }
    }

    /// Positions the stream for ours' draw `key` at census frame `f`.
    fn seek(&mut self, f: i64, key: &str) {
        if self.fill.is_empty() {
            return;
        }
        while self.fill.get(self.next).is_some_and(|d| d.f < f) {
            self.next += 1;
        }
        let hit = self.fill[self.next..].iter().take_while(|d| d.f == f).position(|d| d.key == key);
        match hit {
            Some(i) => {
                self.g.s = self.fill[self.next + i].s0;
                self.next += i + 1;
            }
            None if self.unmatched.len() < 64 => {
                let near = self.fill.get(self.next).map(|d| (d.f, d.key.as_str()));
                tracing::debug!(target: "lockstep", "fill: no {key} at frame {f} (census next {near:?})");
                self.unmatched.push((f, key.to_owned()));
            }
            None => {}
        }
    }
}

/// The shared generator positioned for `key`'s draw, if lockstep has one.
pub fn take(world: &mut World, key: &str) -> Option<UnityRandom> {
    if !world.contains_resource::<Shared>() {
        return None;
    }
    let frame = world.resource::<SimTime>().frame;
    let mut s = world.get_resource_mut::<Shared>()?;
    let f = frame as i64 - s.start as i64;
    s.seek(f, key);
    Some(s.g)
}

pub fn put(world: &mut World, g: UnityRandom) {
    if let Some(mut s) = world.get_resource_mut::<Shared>() {
        s.g = g;
    }
}
