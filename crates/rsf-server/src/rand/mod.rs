//! Per-site random draws. Ported code names the vanilla method its `UnityEngine.Random` call
//! sits in (`rand::range(world, "AimConeUtil.GetModifiedAimConeDirection", a, b)`). A replay of a
//! recording made with tools/tap's rand records (`rsf.pins` `draws`) re-runs Unity's generator from
//! the state vanilla had when that method's call began, so the draws are vanilla's bit for bit;
//! anything else draws from [`SimRng`] exactly as before. See docs/net/REPLAY.md.
//!
//! A recorded call is `(s0, s1)`: the state before and after. The first draw of a site opens its
//! next call at `s0`; once the generator reaches `s1` the call is complete and the next draw opens
//! the following one — so no begin/end bookkeeping is needed, and calls that drew nothing (not
//! recorded) take nothing. Vanilla has one global stream: a call nested in another advances it, so
//! before a call draws, if the state after the last pinned draw of any site (`cursor`) lies ahead
//! on this call's own path to its `s1`, the call jumps there — an outer call resuming after an
//! inner one, or opening after a nested call that our port happens to draw first.

pub mod unity;

use std::collections::{HashMap, VecDeque};

use bevy_ecs::prelude::*;

pub use unity::UnityRandom;

use crate::sim::SimRng;

/// One recorded call: Random.State before and after.
pub type Call = ([u32; 4], [u32; 4]);

#[derive(Debug, Default)]
struct Site {
    calls: VecDeque<Call>,
    live: Option<(UnityRandom, [u32; 4])>,
}

/// The recording's calls per site, in order (`rsf.pins` `draws`).
#[derive(Resource, Debug, Default)]
pub struct Draws {
    sites: HashMap<String, Site>,
    cursor: Option<[u32; 4]>,
}

/// Longest stretch of one recorded call searched for the cursor.
const MAX_CALL_DRAWS: usize = 4096;

/// Whether `target` is reached stepping from `from` before passing `end`.
fn ahead(from: [u32; 4], target: [u32; 4], end: [u32; 4]) -> bool {
    let mut g = UnityRandom::from_state(from);
    for _ in 0..MAX_CALL_DRAWS {
        if g.s == end {
            return false;
        }
        g.next_u32();
        if g.s == target {
            return true;
        }
    }
    false
}

impl Draws {
    /// `draws`: site → `[s0 (4 words), s1 (4 words)]` per call.
    pub fn new(draws: HashMap<String, Vec<[u32; 8]>>) -> Self {
        let sites = draws
            .into_iter()
            .map(|(site, calls)| {
                let calls = calls
                    .into_iter()
                    .map(|c| ([c[0], c[1], c[2], c[3]], [c[4], c[5], c[6], c[7]]))
                    .collect();
                (site, Site { calls, live: None })
            })
            .collect();
        Self { sites, cursor: None }
    }

    /// The generator for `site`'s current call, opening the next one when the last is done.
    fn generator(&mut self, site: &str) -> Option<&mut UnityRandom> {
        let cursor = self.cursor;
        let s = self.sites.get_mut(site)?;
        if s.live.as_ref().is_none_or(|(g, end)| g.s == *end) {
            let (s0, s1) = s.calls.pop_front()?;
            s.live = Some((UnityRandom::from_state(s0), s1));
        }
        let (g, end) = s.live.as_mut()?;
        if let Some(c) = cursor.filter(|&c| c != g.s && ahead(g.s, c, *end)) {
            g.s = c;
        }
        Some(g)
    }

    fn draw<R>(&mut self, site: &str, f: impl FnOnce(&mut UnityRandom) -> R) -> Option<R> {
        let g = self.generator(site)?;
        let r = f(g);
        let st = g.s;
        self.cursor = Some(st);
        Some(r)
    }
}

/// Whether the recording has calls of `site` (its draws replay; snapshot pins are then moot).
pub fn recorded(world: &World, site: &str) -> bool {
    world.get_resource::<Draws>().is_some_and(|d| d.sites.contains_key(site))
}

fn pinned<R>(world: &mut World, site: &str, f: impl FnOnce(&mut UnityRandom) -> R) -> Option<R> {
    world.get_resource_mut::<Draws>()?.draw(site, f)
}

/// `Random.value` in `site`.
pub fn value(world: &mut World, site: &str) -> f32 {
    pinned(world, site, UnityRandom::value).unwrap_or_else(|| world.resource_mut::<SimRng>().value())
}

/// `Random.Range(float, float)` in `site`.
pub fn range(world: &mut World, site: &str, min: f32, max: f32) -> f32 {
    pinned(world, site, |g| g.range(min, max))
        .unwrap_or_else(|| world.resource_mut::<SimRng>().range(min, max))
}

/// `Random.Range(float, float)` vanilla draws right after a recorded call, in an unrecorded method
/// (`StartLootRefreshCountdown` after `PopulateLoot`): a replay continues the stream from the
/// cursor and leaves [`SimRng`] as it is, so the unrecorded draw shifts nothing else — also at a
/// replay's startup, before [`Draws`] is in (`sim::Sim::new` places pinned containers first).
pub fn range_after_recorded(world: &mut World, min: f32, max: f32) -> f32 {
    if let Some(c) = world.get_resource::<Draws>().and_then(|d| d.cursor) {
        return UnityRandom::from_state(c).range(min, max);
    }
    let replay = world.contains_resource::<Draws>()
        || world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.hold_clock || p.live_save);
    if replay {
        world.resource::<SimRng>().clone().range(min, max)
    } else {
        world.resource_mut::<SimRng>().range(min, max)
    }
}

/// `Random.Range(int, int)` in `site`.
pub fn range_int(world: &mut World, site: &str, min: i32, max: i32) -> i32 {
    pinned(world, site, |g| g.range_int(min, max))
        .unwrap_or_else(|| world.resource_mut::<SimRng>().range_int(min, max))
}

/// The draws a function taking a generator makes (`ResourceDispenser.GiveResources` &c.).
pub trait Draw {
    fn value(&mut self) -> f32;
    fn range(&mut self, min: f32, max: f32) -> f32;
    fn range_int(&mut self, min: i32, max: i32) -> i32;
}

impl Draw for SimRng {
    fn value(&mut self) -> f32 {
        SimRng::value(self)
    }
    fn range(&mut self, min: f32, max: f32) -> f32 {
        SimRng::range(self, min, max)
    }
    fn range_int(&mut self, min: i32, max: i32) -> i32 {
        SimRng::range_int(self, min, max)
    }
}

impl Draw for UnityRandom {
    fn value(&mut self) -> f32 {
        UnityRandom::value(self)
    }
    fn range(&mut self, min: f32, max: f32) -> f32 {
        UnityRandom::range(self, min, max)
    }
    fn range_int(&mut self, min: i32, max: i32) -> i32 {
        UnityRandom::range_int(self, min, max)
    }
}

/// A site's generator taken out of the world for a function that takes one: the recorded
/// call's (pinned) or the [`SimRng`] itself. Hand it back with [`put`].
pub enum SiteRng {
    Unity(UnityRandom),
    Sim(SimRng),
}

impl Draw for SiteRng {
    fn value(&mut self) -> f32 {
        match self {
            Self::Unity(g) => g.value(),
            Self::Sim(g) => g.value(),
        }
    }
    fn range(&mut self, min: f32, max: f32) -> f32 {
        match self {
            Self::Unity(g) => g.range(min, max),
            Self::Sim(g) => g.range(min, max),
        }
    }
    fn range_int(&mut self, min: i32, max: i32) -> i32 {
        match self {
            Self::Unity(g) => g.range_int(min, max),
            Self::Sim(g) => g.range_int(min, max),
        }
    }
}

/// `site`'s generator, opening its next recorded call (as a draw would).
pub fn take(world: &mut World, site: &str) -> SiteRng {
    match world.get_resource_mut::<Draws>().and_then(|mut d| d.generator(site).copied()) {
        Some(g) => SiteRng::Unity(g),
        None => SiteRng::Sim(world.resource::<SimRng>().clone()),
    }
}

/// Hands back what [`take`] gave, advanced.
pub fn put(world: &mut World, site: &str, r: SiteRng) {
    match r {
        SiteRng::Sim(g) => *world.resource_mut::<SimRng>() = g,
        SiteRng::Unity(g) => {
            if let Some(mut d) = world.get_resource_mut::<Draws>() {
                if let Some((live, _)) = d.sites.get_mut(site).and_then(|s| s.live.as_mut()) {
                    *live = g;
                }
                d.cursor = Some(g.s);
            }
        }
    }
}

/// `Random.insideUnitCircle` in `site` (unpinned: rejection-sampled over [`SimRng`]).
pub fn inside_unit_circle(world: &mut World, site: &str) -> (f32, f32) {
    if let Some(p) = pinned(world, site, UnityRandom::inside_unit_circle) {
        return p;
    }
    let mut rng = world.resource_mut::<SimRng>();
    loop {
        let (x, y) = (rng.range(-1.0, 1.0), rng.range(-1.0, 1.0));
        if x * x + y * y <= 1.0 {
            return (x, y);
        }
    }
}

/// `Random.insideUnitSphere` in `site` (unpinned: rejection-sampled over [`SimRng`]).
pub fn inside_unit_sphere(world: &mut World, site: &str) -> [f32; 3] {
    if let Some(p) = pinned(world, site, UnityRandom::inside_unit_sphere) {
        return p;
    }
    let mut rng = world.resource_mut::<SimRng>();
    loop {
        let p = [rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), rng.range(-1.0, 1.0)];
        if p.iter().map(|c| c * c).sum::<f32>() <= 1.0 {
            return p;
        }
    }
}

#[cfg(test)]
mod tests;
