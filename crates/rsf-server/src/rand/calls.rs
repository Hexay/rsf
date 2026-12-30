//! Draws one vanilla call makes back to back: one census seek for all of them, each of its
//! draws taken.

use std::panic::Location;

use bevy_ecs::prelude::*;

use super::log::{self, Gen};
use super::{Draws, SimStreams, UnityRandom, shared};
use crate::sim::SimRng;

/// While present, every draw comes from this site's open recorded call: vanilla has one global
/// stream, and ours makes the call's nested draws (a fresh boot's SubFill spawning a tree, a junk
/// pile) under their own sites. See [`with_nested`].
#[derive(Resource)]
struct Nested(&'static str);

/// `f` with every draw taken from `outer`'s open recorded call (none open: as usual).
pub fn with_nested<R>(world: &mut World, outer: &'static str, f: impl FnOnce(&mut World) -> R) -> R {
    let prev = world.remove_resource::<Nested>();
    world.insert_resource(Nested(outer));
    let r = f(world);
    world.remove_resource::<Nested>();
    if let Some(p) = prev {
        world.insert_resource(p);
    }
    r
}

/// The active [`with_nested`] site.
pub(super) fn nested_outer(world: &World) -> Option<&'static str> {
    world.get_resource::<Nested>().map(|n| n.0)
}

/// Whether a [`with_nested`] site's recorded call is open (its draws are pinned).
pub fn nested_open(world: &World) -> bool {
    let (Some(n), Some(d)) = (world.get_resource::<Nested>(), world.get_resource::<Draws>()) else { return false };
    d.sites.get(n.0).and_then(|s| s.live.as_ref()).is_some_and(|(g, end, _)| g.s != *end)
}

/// The [`Nested`] site's pinned draw: from its open call, or, for a site the recording lacks,
/// its next one when none is open (a spawn group's first draw opens its SpawnInitial call);
/// none once the open call is drawn to its end. A site with recordings of its own replays them
/// first; only once they can't serve it (`own_tried`) does it draw inside the open call, where
/// vanilla's draw happened (livestock-spawninit: SubFill's inner sites must keep their own).
fn nested<R>(world: &mut World, site: &str, own_tried: bool, at: &Location, pin: impl FnOnce(&mut UnityRandom) -> R) -> Option<R> {
    let outer = world.get_resource::<Nested>()?.0;
    let d = world.get_resource::<Draws>()?;
    let live = d.sites.get(outer)?.live.as_ref();
    if d.sites.contains_key(site) && site != outer && (live.is_none() || !own_tried) {
        return None;
    }
    match live {
        Some((g, end, _)) if g.s == *end => return None,
        // only draws recorded from vanilla's start open the next call (windows: pinned only inside an open one)
        None if !(crate::determinism::start::boots_fresh(world) || world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.boot)) => return None,
        _ => {}
    }
    let (r, call, s0, s1) = world.resource_mut::<Draws>().draw(outer, pin)?;
    log::record(world, outer, Gen::Pin(call), s0, s1, at);
    Some(r)
}

/// `super::draw_keyed` for a call of `n` draws (the census lists each).
pub(super) fn draw_keyed_n<R>(
    world: &mut World,
    site: &str,
    key: &str,
    n: usize,
    at: &Location,
    pin: impl Fn(&mut UnityRandom) -> R,
    sim: impl FnOnce(&mut SimRng) -> R,
) -> R {
    if let Some(r) = nested(world, site, false, at, &pin) {
        return r;
    }
    if let Some((r, call, s0, s1)) = world.get_resource_mut::<Draws>().and_then(|mut d| d.draw(site, &pin)) {
        log::record(world, site, Gen::Pin(call), s0, s1, at);
        return r;
    }
    sim_draw_n(world, site, key, n, at, pin, sim)
}

/// `super::sim_draw` for a call of `n` draws.
pub(super) fn sim_draw_n<R>(
    world: &mut World,
    site: &str,
    key: &str,
    n: usize,
    at: &Location,
    unity: impl Fn(&mut UnityRandom) -> R,
    sim: impl FnOnce(&mut SimRng) -> R,
) -> R {
    if let Some(r) = nested(world, site, true, at, &unity) {
        return r;
    }
    if let Some(mut g) = shared::take_n(world, key, n) {
        let s0 = g.s;
        let r = unity(&mut g);
        shared::put(world, g);
        log::record_keyed(world, site, (key != site).then_some(key), Gen::Shared, s0, g.s, at);
        return r;
    }
    let mut streams = world.resource_mut::<SimStreams>();
    let g = streams.get(site);
    let s0 = g.state();
    let r = sim(g);
    let s1 = g.state();
    log::record(world, site, Gen::Sim, log::sim_words(s0), log::sim_words(s1), at);
    r
}

/// `Vector3Ex.Range(min, max)` called from `site`: x, y, z (the census keys it `Vector3Ex.Range`).
#[track_caller]
pub fn vector3_range(world: &mut World, site: &str, min: f32, max: f32) -> [f32; 3] {
    draw_keyed_n(
        world,
        site,
        "Vector3Ex.Range",
        3,
        Location::caller(),
        |g: &mut UnityRandom| [g.range(min, max), g.range(min, max), g.range(min, max)],
        |g: &mut SimRng| [g.range(min, max), g.range(min, max), g.range(min, max)],
    )
}

/// `Random.rotation` (four draws) in `site`: `[x, y, z, w]`.
#[track_caller]
pub fn rotation(world: &mut World, site: &str) -> [f32; 4] {
    draw_keyed_n(world, site, site, 4, Location::caller(), UnityRandom::rotation, |g: &mut SimRng| {
        let q = [g.range(1.0, -1.0), g.range(1.0, -1.0), g.range(1.0, -1.0), g.range(1.0, -1.0)];
        let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        q.map(|c| c / n)
    })
}

/// `Random.rotationUniform` (three draws) in `site`: `[x, y, z, w]`.
#[track_caller]
pub fn rotation_uniform(world: &mut World, site: &str) -> [f32; 4] {
    draw_keyed_n(world, site, site, 3, Location::caller(), UnityRandom::rotation_uniform, |g: &mut SimRng| {
        let u = g.range(0.0, 1.0);
        let (a, b) = (g.range(0.0, std::f32::consts::TAU), g.range(0.0, std::f32::consts::TAU));
        let (i, j) = ((1.0 - u).sqrt(), u.sqrt());
        [i * a.sin(), i * a.cos(), j * b.sin(), j * b.cos()]
    })
}

/// `Random.onUnitSphere` (two draws) in `site`.
#[track_caller]
pub fn on_unit_sphere(world: &mut World, site: &str) -> [f32; 3] {
    draw_keyed_n(world, site, site, 2, Location::caller(), UnityRandom::on_unit_sphere, |g: &mut SimRng| {
        let (z, a) = (g.range(-1.0, 1.0), g.range(0.0, std::f32::consts::TAU));
        let r = (1.0 - z * z).sqrt();
        [r * a.cos(), r * a.sin(), z]
    })
}

/// Two `Random.Range(float, float)` draws in one call of `site`.
#[track_caller]
pub fn range2(world: &mut World, site: &str, (a0, a1): (f32, f32), (b0, b1): (f32, f32)) -> (f32, f32) {
    draw_keyed_n(
        world,
        site,
        site,
        2,
        Location::caller(),
        |g: &mut UnityRandom| (g.range(a0, a1), g.range(b0, b1)),
        |g: &mut SimRng| (g.range(a0, a1), g.range(b0, b1)),
    )
}

/// `Random.Range(float, float)` then `Random.Range(int, int)` in one call of `site`.
#[track_caller]
pub fn range_then_int(world: &mut World, site: &str, (a0, a1): (f32, f32), (b0, b1): (i32, i32)) -> (f32, i32) {
    draw_keyed_n(
        world,
        site,
        site,
        2,
        Location::caller(),
        |g: &mut UnityRandom| (g.range(a0, a1), g.range_int(b0, b1)),
        |g: &mut SimRng| (g.range(a0, a1), g.range_int(b0, b1)),
    )
}
