//! Per-site random draws. Ported code names the vanilla method its `UnityEngine.Random` call
//! sits in (`rand::range(world, "AimConeUtil.GetModifiedAimConeDirection", a, b)`). A replay of a
//! recording made with tools/tap's rand records (`rsf.pins` `draws`) re-runs Unity's generator from
//! the state vanilla had when that method's call began, so the draws are vanilla's bit for bit;
//! anything else draws from the site's own [`SimRng`] ([`SimStreams`]). See docs/net/REPLAY.md.
//! Every draw goes to the draw log when `+rsf.randlog` is set ([`log`]).
//!
//! A recorded call is `(s0, s1)`: the state before and after. The first draw of a site opens its
//! next call at `s0`; once the generator reaches `s1` the call is complete and the next draw opens
//! the following one — so no begin/end bookkeeping is needed, and calls that drew nothing (not
//! recorded) take nothing. Vanilla has one global stream: a call nested in another advances it, so
//! before a call draws, if the state after the last pinned draw of any site (`cursor`) lies ahead
//! on this call's own path to its `s1`, the call jumps there — an outer call resuming after an
//! inner one, or opening after a nested call that our port happens to draw first.

mod calls;
pub mod jitter;
pub mod lend;
pub mod log;
pub mod shared;
mod site_rng;
mod streams;
pub mod unity;

use std::collections::{HashMap, VecDeque};
use std::panic::Location;

use bevy_ecs::prelude::*;

pub use calls::{on_unit_sphere, range_then_int, range2, rotation, vector3_range, with_nested};
pub use site_rng::{Draw, SiteRng, put, take};
pub use streams::SimStreams;
pub use unity::UnityRandom;

use crate::sim::SimRng;
use log::Gen;

/// One recorded call: Random.State before and after.
pub type Call = ([u32; 4], [u32; 4]);

/// Calls with a tag (`rsf.pins` `draw_tags`: the loot container whose `SpawnLoot` made them, 0 =
/// none) open only inside [`with_scope`] of that tag, and untagged ones only outside any; a
/// site without tags opens its calls in order.
#[derive(Debug, Default)]
struct Site {
    calls: VecDeque<(Call, u64)>,
    live: Option<(UnityRandom, [u32; 4], u64)>,
    /// Calls opened so far (the live one is `opened - 1`).
    opened: usize,
    tagged: bool,
}

/// The recording's calls per site, in order (`rsf.pins` `draws`).
#[derive(Resource, Debug, Default)]
pub struct Draws {
    sites: HashMap<String, Site>,
    cursor: Option<[u32; 4]>,
    scope: u64,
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
        Self::tagged(draws, &HashMap::new())
    }

    /// `new` with `tags`: site → one tag per call (missing = 0).
    pub fn tagged(draws: HashMap<String, Vec<[u32; 8]>>, tags: &HashMap<String, Vec<u64>>) -> Self {
        let sites = draws
            .into_iter()
            .map(|(site, calls)| {
                let t = tags.get(&site).map_or(&[][..], Vec::as_slice);
                let calls = calls
                    .into_iter()
                    .enumerate()
                    .map(|(i, c)| (([c[0], c[1], c[2], c[3]], [c[4], c[5], c[6], c[7]]), t.get(i).copied().unwrap_or(0)))
                    .collect();
                let tagged = t.iter().any(|&x| x != 0);
                (site, Site { calls, live: None, opened: 0, tagged })
            })
            .collect();
        Self { sites, cursor: None, scope: 0 }
    }

    /// Whether a call tagged `tag` is still unopened.
    pub fn tag_open(&self, tag: u64) -> bool {
        self.sites.values().any(|s| s.calls.iter().any(|c| c.1 == tag))
    }

    /// The generator for `site`'s current call and that call's index, opening the next one (of
    /// this scope's) when the last is done or another scope's.
    fn generator(&mut self, site: &str) -> Option<(&mut UnityRandom, usize)> {
        let (cursor, scope) = (self.cursor, self.scope);
        let s = self.sites.get_mut(site)?;
        let want = if s.tagged { scope } else { 0 };
        if s.live.as_ref().is_none_or(|(g, end, tag)| g.s == *end || (s.tagged && *tag != want)) {
            let i = if s.tagged { s.calls.iter().position(|c| c.1 == want)? } else { 0 };
            let ((s0, s1), tag) = s.calls.remove(i)?;
            s.live = Some((UnityRandom::from_state(s0), s1, tag));
            s.opened += 1;
        }
        let call = s.opened - 1;
        let (g, end, _) = s.live.as_mut()?;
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

    fn end_call(&mut self, site: &str) {
        if let Some(s) = self.sites.get_mut(site) {
            s.live = None;
        }
    }

    /// Cursor to `state` only inside an open SubFill call (fresh boots). Gotcha: windows' next loot
    /// call starts at the old cursor (vehicles3-deepsea SpawnIntoContainer call 19).
    fn advance_within_live(&mut self, state: [u32; 4]) {
        if self.sites.get("DensitySpawnPopulation.SubFill").and_then(|s| s.live.as_ref()).is_some_and(|(g, end, _)| g.s != *end && ahead(g.s, state, *end)) {
            self.cursor = Some(state);
        }
    }
}

/// Ends `site`'s live call: vanilla's call draws more than ours' port does (unported nested
/// draws), so without it the next call of the site would continue this one's stream.
pub fn end_call(world: &mut World, site: &str) {
    if let Some(mut d) = world.get_resource_mut::<Draws>() {
        d.end_call(site);
    }
}

/// `f` drawing as `tag`'s calls (`Site`'s tags; `None` = untagged ones).
pub fn with_scope<R>(world: &mut World, tag: Option<u64>, f: impl FnOnce(&mut World) -> R) -> R {
    let set = |world: &mut World, t: u64| world.get_resource_mut::<Draws>().map(|mut d| std::mem::replace(&mut d.scope, t));
    let prev = set(world, tag.unwrap_or(0));
    let r = f(world);
    if let Some(p) = prev {
        set(world, p);
    }
    r
}

/// Whether the recording has calls of `site` (its draws replay; snapshot pins are then moot).
pub fn recorded(world: &World, site: &str) -> bool {
    world.get_resource::<Draws>().is_some_and(|d| d.sites.contains_key(site))
}

/// `site`'s pinned draw when the recording has its calls, else [`sim_draw`] under lockstep fill
/// key `key` (the census names the innermost vanilla method, recordings the outer one).
fn draw_keyed<R>(
    world: &mut World,
    site: &str,
    key: &str,
    at: &Location,
    pin: impl Fn(&mut UnityRandom) -> R,
    sim: impl FnOnce(&mut SimRng) -> R,
) -> R {
    calls::draw_keyed_n(world, site, key, 1, at, pin, sim)
}

/// [`range`] filled as census key `key` under lockstep ([`draw_keyed`]).
#[track_caller]
pub fn range_as(world: &mut World, site: &str, key: &str, min: f32, max: f32) -> f32 {
    draw_keyed(world, site, key, Location::caller(), |g| g.range(min, max), |g| g.range(min, max))
}

/// [`range_int`] filled as census key `key` under lockstep ([`draw_keyed`]).
#[track_caller]
pub fn range_int_as(world: &mut World, site: &str, key: &str, min: i32, max: i32) -> i32 {
    draw_keyed(world, site, key, Location::caller(), |g| g.range_int(min, max), |g| g.range_int(min, max))
}

/// An unpinned draw: lockstep's [`shared`] stream (`unity`, fill key `key`), else `sim` over
/// the site's own stream.
fn sim_draw<R>(
    world: &mut World,
    site: &str,
    key: &str,
    at: &Location,
    unity: impl Fn(&mut UnityRandom) -> R,
    sim: impl FnOnce(&mut SimRng) -> R,
) -> R {
    calls::sim_draw_n(world, site, key, 1, at, unity, sim)
}

/// `Random.Range(float, float)` in `site`, never pinned, under fill key `key`
/// (`InvokeHandlerBase.DoTick`'s jitter: `determinism::census::jitter_key`).
#[track_caller]
pub fn keyed_range(world: &mut World, site: &str, key: &str, min: f32, max: f32) -> f32 {
    sim_draw(world, site, key, Location::caller(), |g| g.range(min, max), |g| g.range(min, max))
}

/// `Random.value` in `site`.
#[track_caller]
pub fn value(world: &mut World, site: &str) -> f32 {
    draw_keyed(world, site, site, Location::caller(), UnityRandom::value, SimRng::value)
}

/// `Random.Range(float, float)` in `site`.
#[track_caller]
pub fn range(world: &mut World, site: &str, min: f32, max: f32) -> f32 {
    draw_keyed(world, site, site, Location::caller(), |g| g.range(min, max), |g| g.range(min, max))
}

/// `Random.Range(float, float)` in `site` from its own stream even when the recording has the
/// site's calls: ours doesn't make vanilla's draws there (yet), so pinning would misalign them.
#[track_caller]
pub fn unpinned_range(world: &mut World, site: &str, min: f32, max: f32) -> f32 {
    sim_draw(world, site, site, Location::caller(), |g| g.range(min, max), |g| g.range(min, max))
}

/// `Random.Range(int, int)` in `site`, unpinned as [`unpinned_range`].
#[track_caller]
pub fn unpinned_range_int(world: &mut World, site: &str, min: i32, max: i32) -> i32 {
    sim_draw(world, site, site, Location::caller(), |g| g.range_int(min, max), |g| g.range_int(min, max))
}

/// `Random.value` in `site`, unpinned as [`unpinned_range`].
#[track_caller]
pub fn unpinned_value(world: &mut World, site: &str) -> f32 {
    sim_draw(world, site, site, Location::caller(), UnityRandom::value, SimRng::value)
}

/// `Random.Range(float, float)` vanilla draws right after a recorded call, in an unrecorded method
/// `site` (`StartLootRefreshCountdown` after `PopulateLoot`): a replay continues vanilla's stream
/// from the cursor (`Draws::advance_within_live`); before any pinned draw it is the site's own stream.
#[track_caller]
pub fn range_after_recorded(world: &mut World, site: &str, min: f32, max: f32) -> f32 {
    let at = Location::caller();
    if let Some(c) = world.get_resource::<Draws>().and_then(|d| d.cursor) {
        let mut g = UnityRandom::from_state(c);
        let r = g.range(min, max);
        log::record(world, site, Gen::Cursor, c, g.s, at);
        world.resource_mut::<Draws>().advance_within_live(g.s);
        return r;
    }
    sim_draw(world, site, site, at, |g| g.range(min, max), |g| g.range(min, max))
}

/// `Random.Range(int, int)` in `site`.
#[track_caller]
pub fn range_int(world: &mut World, site: &str, min: i32, max: i32) -> i32 {
    draw_keyed(world, site, site, Location::caller(), |g| g.range_int(min, max), |g| g.range_int(min, max))
}

/// `Random.insideUnitCircle` in `site` (two census draws; unpinned: rejection-sampled over
/// [`SimRng`]).
#[track_caller]
pub fn inside_unit_circle(world: &mut World, site: &str) -> (f32, f32) {
    calls::draw_keyed_n(world, site, site, 2, Location::caller(), UnityRandom::inside_unit_circle, |rng| loop {
        let (x, y) = (rng.range(-1.0, 1.0), rng.range(-1.0, 1.0));
        if x * x + y * y <= 1.0 {
            return (x, y);
        }
    })
}

/// `Random.insideUnitSphere` in `site` (three census draws; unpinned: rejection-sampled over
/// [`SimRng`]).
#[track_caller]
pub fn inside_unit_sphere(world: &mut World, site: &str) -> [f32; 3] {
    calls::draw_keyed_n(world, site, site, 3, Location::caller(), UnityRandom::inside_unit_sphere, |rng| loop {
        let p = [rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), rng.range(-1.0, 1.0)];
        if p.iter().map(|c| c * c).sum::<f32>() <= 1.0 {
            return p;
        }
    })
}

#[cfg(test)]
mod tests;
