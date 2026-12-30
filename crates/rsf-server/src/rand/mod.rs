//! Per-site random draws. Ported code names the vanilla method its `UnityEngine.Random` call
//! sits in (`rand::range(world, "AimConeUtil.GetModifiedAimConeDirection", a, b)`). A replay of a
//! recording made with tools/tap's rand records (`rsf.pins` `draws`) re-runs Unity's generator from
//! the state vanilla had when that method's call began, so the draws are vanilla's bit for bit;
//! anything else draws from the site's own [`SimRng`] ([`SimStreams`]). See docs/net/replay/HOW-IT-WORKS.md § How it works (Pins).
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
mod draws;
pub mod jitter;
pub mod lend;
pub mod log;
pub mod shared;
mod site_rng;
mod streams;
pub mod unity;

use std::panic::Location;

use bevy_ecs::prelude::*;

pub use draws::{Call, Draws, short_site};
use draws::MAX_CALL_DRAWS;
pub use calls::{nested_open, on_unit_sphere, range_then_int, range2, rotation, rotation_uniform, vector3_range, with_nested};
pub use site_rng::{Draw, SiteRng, put, take};
pub use streams::SimStreams;
pub use unity::UnityRandom;

use crate::sim::SimRng;
use log::Gen;

/// Labels what draws next (a SubFill's population) so a spill names it ([`Draws::generator`]).
pub fn set_label(world: &mut World, site: &str, label: &str) {
    if let Some(mut d) = world.get_resource_mut::<Draws>() {
        d.label = label.to_owned();
        d.label_site = site.to_owned();
    }
}

/// Ends `site`'s live call: vanilla's call draws more than ours' port does (unported nested
/// draws), so without it the next call of the site would continue this one's stream.
pub fn end_call(world: &mut World, site: &str) {
    if let Some(mut d) = world.get_resource_mut::<Draws>() {
        d.end_call(site);
    }
}

/// `f` as one vanilla call of `site`, recorded iff it draws (untagged sites): `Draws::begin_span`.
pub fn with_span<R>(world: &mut World, site: &str, f: impl FnOnce(&mut World) -> R) -> R {
    if let Some(mut d) = world.get_resource_mut::<Draws>() {
        d.begin_span(site);
    }
    let r = f(world);
    if let Some(mut d) = world.get_resource_mut::<Draws>() {
        d.end_span(site);
    }
    r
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

/// The index of `site`'s open recorded call (`None` when none is open).
pub fn open_call(world: &World, site: &str) -> Option<usize> {
    let s = world.get_resource::<Draws>()?.sites.get(site)?;
    s.live.as_ref().map(|_| s.opened - 1)
}

/// Whether the recording has calls of `site` (its draws replay; snapshot pins are then moot).
pub fn recorded(world: &World, site: &str) -> bool {
    world.get_resource::<Draws>().is_some_and(|d| d.sites.contains_key(site))
}

/// `site`'s pinned draw alone (`None`: no recorded call of it to draw from) and the state after it.
#[track_caller]
pub fn pinned<R>(world: &mut World, site: &str, pin: impl FnOnce(&mut UnityRandom) -> R) -> Option<(R, [u32; 4])> {
    let (r, call, s0, s1) = world.get_resource_mut::<Draws>()?.draw(site, pin)?;
    log::record(world, site, Gen::Pin(call), s0, s1, Location::caller());
    Some((r, s1))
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

/// [`value`] filled as census key `key` under lockstep ([`draw_keyed`]).
#[track_caller]
pub fn value_as(world: &mut World, site: &str, key: &str) -> f32 {
    draw_keyed(world, site, key, Location::caller(), UnityRandom::value, SimRng::value)
}

/// [`range_int`] filled as census key `key` under lockstep ([`draw_keyed`]).
#[track_caller]
pub fn range_int_as(world: &mut World, site: &str, key: &str, min: i32, max: i32) -> i32 {
    // Unity's RandomRangeInt returns min for an empty range without drawing (no census record)
    if min == max {
        return min;
    }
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
    // see range_int_as
    if min == max {
        return min;
    }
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
    after_recorded(world, site, Location::caller(), |g| g.range(min, max), |g| g.range(min, max))
}

/// `Random.value` as [`range_after_recorded`] (`Wolf2FSM.Hurt` after `SenseComponent.Hurt`).
#[track_caller]
pub fn value_after_recorded(world: &mut World, site: &str) -> f32 {
    after_recorded(world, site, Location::caller(), UnityRandom::value, SimRng::value)
}

fn after_recorded<R>(
    world: &mut World,
    site: &str,
    at: &Location,
    unity: impl Fn(&mut UnityRandom) -> R,
    sim: impl FnOnce(&mut SimRng) -> R,
) -> R {
    // lockstep's window draws from the live stream: the cursor there is a stale boot pin's
    let lockstep = world.contains_resource::<shared::Shared>();
    if let Some(c) = world.get_resource::<Draws>().and_then(|d| d.cursor).filter(|_| !lockstep) {
        let mut g = UnityRandom::from_state(c);
        let r = unity(&mut g);
        log::record(world, site, Gen::Cursor, c, g.s, at);
        let outer = calls::nested_outer(world);
        world.resource_mut::<Draws>().advance_within_live(outer, g.s);
        return r;
    }
    sim_draw(world, site, site, at, unity, sim)
}

/// `Random.Range(int, int)` in `site`.
#[track_caller]
pub fn range_int(world: &mut World, site: &str, min: i32, max: i32) -> i32 {
    range_int_as(world, site, site, min, max)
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
