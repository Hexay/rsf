//! Per-site random draws. Ported code names the vanilla method its `UnityEngine.Random` call
//! sits in (`rand::range(world, "AimConeUtil.GetModifiedAimConeDirection", a, b)`). A replay of a
//! recording made with tools/tap's rand records (`rsf.pins` `draws`) re-runs Unity's generator from
//! the state vanilla had when that method's call began, so the draws are vanilla's bit for bit;
//! anything else draws from [`SimRng`] exactly as before. See docs/net/REPLAY.md. Every draw
//! goes to the draw log when `+rsf.randlog` is set ([`log`]).
//!
//! A recorded call is `(s0, s1)`: the state before and after. The first draw of a site opens its
//! next call at `s0`; once the generator reaches `s1` the call is complete and the next draw opens
//! the following one — so no begin/end bookkeeping is needed, and calls that drew nothing (not
//! recorded) take nothing. Vanilla has one global stream: a call nested in another advances it, so
//! before a call draws, if the state after the last pinned draw of any site (`cursor`) lies ahead
//! on this call's own path to its `s1`, the call jumps there — an outer call resuming after an
//! inner one, or opening after a nested call that our port happens to draw first.

pub mod log;
mod site_rng;
pub mod unity;

use std::collections::{HashMap, VecDeque};
use std::panic::Location;

use bevy_ecs::prelude::*;

pub use site_rng::{Draw, SiteRng, put, take};
pub use unity::UnityRandom;

use crate::sim::SimRng;
use log::Gen;

/// One recorded call: Random.State before and after.
pub type Call = ([u32; 4], [u32; 4]);

#[derive(Debug, Default)]
struct Site {
    calls: VecDeque<Call>,
    live: Option<(UnityRandom, [u32; 4])>,
    /// Calls opened so far (the live one is `opened - 1`).
    opened: usize,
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
                (site, Site { calls, live: None, opened: 0 })
            })
            .collect();
        Self { sites, cursor: None }
    }

    /// The generator for `site`'s current call and that call's index, opening the next one when
    /// the last is done.
    fn generator(&mut self, site: &str) -> Option<(&mut UnityRandom, usize)> {
        let cursor = self.cursor;
        let s = self.sites.get_mut(site)?;
        if s.live.as_ref().is_none_or(|(g, end)| g.s == *end) {
            let (s0, s1) = s.calls.pop_front()?;
            s.live = Some((UnityRandom::from_state(s0), s1));
            s.opened += 1;
        }
        let call = s.opened - 1;
        let (g, end) = s.live.as_mut()?;
        if let Some(c) = cursor.filter(|&c| c != g.s && ahead(g.s, c, *end)) {
            g.s = c;
        }
        Some((g, call))
    }

    /// `f`'s result, the call's index, and the state before and after.
    fn draw<R>(&mut self, site: &str, f: impl FnOnce(&mut UnityRandom) -> R) -> Option<(R, usize, [u32; 4], [u32; 4])> {
        let (g, call) = self.generator(site)?;
        let s0 = g.s;
        let r = f(g);
        let s1 = g.s;
        self.cursor = Some(s1);
        Some((r, call, s0, s1))
    }
}

/// Whether the recording has calls of `site` (its draws replay; snapshot pins are then moot).
pub fn recorded(world: &World, site: &str) -> bool {
    world.get_resource::<Draws>().is_some_and(|d| d.sites.contains_key(site))
}

/// `site`'s pinned draw when the recording has its calls, else `sim` over [`SimRng`].
fn draw<R>(
    world: &mut World,
    site: &str,
    at: &Location,
    pin: impl FnOnce(&mut UnityRandom) -> R,
    sim: impl FnOnce(&mut SimRng) -> R,
) -> R {
    if let Some((r, call, s0, s1)) = world.get_resource_mut::<Draws>().and_then(|mut d| d.draw(site, pin)) {
        log::record(world, site, Gen::Pin(call), s0, s1, at);
        return r;
    }
    sim_draw(world, site, at, sim)
}

fn sim_draw<R>(world: &mut World, site: &str, at: &Location, sim: impl FnOnce(&mut SimRng) -> R) -> R {
    let s0 = log::sim_state(world);
    let r = sim(&mut world.resource_mut::<SimRng>());
    log::record(world, site, Gen::Sim, s0, log::sim_state(world), at);
    r
}

/// `Random.value` in `site`.
#[track_caller]
pub fn value(world: &mut World, site: &str) -> f32 {
    draw(world, site, Location::caller(), UnityRandom::value, SimRng::value)
}

/// `Random.Range(float, float)` in `site`.
#[track_caller]
pub fn range(world: &mut World, site: &str, min: f32, max: f32) -> f32 {
    draw(world, site, Location::caller(), |g| g.range(min, max), |g| g.range(min, max))
}

/// `Random.Range(float, float)` in `site` from [`SimRng`] even when the recording has the site's
/// calls: ours doesn't make vanilla's draws there (yet), so pinning would misalign the stream.
#[track_caller]
pub fn unpinned_range(world: &mut World, site: &str, min: f32, max: f32) -> f32 {
    sim_draw(world, site, Location::caller(), |g| g.range(min, max))
}

/// `Random.Range(float, float)` vanilla draws right after a recorded call, in an unrecorded method
/// `site` (`StartLootRefreshCountdown` after `PopulateLoot`): a replay continues the stream from
/// the cursor and leaves [`SimRng`] as it is, so the unrecorded draw shifts nothing else — also at
/// a replay's startup, before [`Draws`] is in (`sim::Sim::new` places pinned containers first).
#[track_caller]
pub fn range_after_recorded(world: &mut World, site: &str, min: f32, max: f32) -> f32 {
    let at = Location::caller();
    if let Some(c) = world.get_resource::<Draws>().and_then(|d| d.cursor) {
        let mut g = UnityRandom::from_state(c);
        let r = g.range(min, max);
        log::record(world, site, Gen::Cursor, c, g.s, at);
        return r;
    }
    let replay = world.contains_resource::<Draws>()
        || world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.hold_clock || p.live_save);
    if !replay {
        return sim_draw(world, site, at, |g| g.range(min, max));
    }
    let mut g = world.resource::<SimRng>().clone();
    let r = g.range(min, max);
    log::record(world, site, Gen::Clone, log::sim_state(world), log::sim_words(g.state()), at);
    r
}

/// `Random.Range(int, int)` in `site`.
#[track_caller]
pub fn range_int(world: &mut World, site: &str, min: i32, max: i32) -> i32 {
    draw(world, site, Location::caller(), |g| g.range_int(min, max), |g| g.range_int(min, max))
}

/// `Random.insideUnitCircle` in `site` (unpinned: rejection-sampled over [`SimRng`]).
#[track_caller]
pub fn inside_unit_circle(world: &mut World, site: &str) -> (f32, f32) {
    draw(world, site, Location::caller(), UnityRandom::inside_unit_circle, |rng| loop {
        let (x, y) = (rng.range(-1.0, 1.0), rng.range(-1.0, 1.0));
        if x * x + y * y <= 1.0 {
            return (x, y);
        }
    })
}

/// `Random.insideUnitSphere` in `site` (unpinned: rejection-sampled over [`SimRng`]).
#[track_caller]
pub fn inside_unit_sphere(world: &mut World, site: &str) -> [f32; 3] {
    draw(world, site, Location::caller(), UnityRandom::inside_unit_sphere, |rng| loop {
        let p = [rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), rng.range(-1.0, 1.0)];
        if p.iter().map(|c| c * c).sum::<f32>() <= 1.0 {
            return p;
        }
    })
}

#[cfg(test)]
mod tests;
