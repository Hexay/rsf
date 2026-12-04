//! A livestock animal no window record restores (a spawn; on a server, every one): its
//! `LivestockAnimalFSM` from `InitShared`, live from its first tick, its draws the world's. In a
//! replay, a puppet or a herd-pinned animal stays pinned unless `rsf.ai.live` with `rsf.livestock`
//! hands it over (its pins then go).

use std::cell::Cell;

use bevy_ecs::prelude::*;
use bevy_ecs::world::WorldId;
use serde_json::Map;

use super::records::Start;
use super::{Animal, SHADOW, class_of, join_queue, open, restore};
use crate::entity::Networkable;
use crate::truth::Prefabs;

thread_local! {
    // the world whose on-demand open was tried (open.rs `fresh`): once, found or not
    static TRIED: Cell<Option<WorldId>> = const { Cell::new(None) };
}

/// port: Rust.Ai.Gen2.LivestockAnimalFSM.InitShared — livestock `e` without a brain gets its FSM
/// in `WaitForNavMesh` and joins defaultWorkQueue; whether it did (`brain::attach`).
#[crate::probe::hit]
pub fn attach(world: &mut World, e: Entity) -> bool {
    let Some((id, handed)) = eligible(world, e) else { return false };
    if !opened(world) {
        return false;
    }
    let now = crate::clocks::vanilla::time(world);
    let built = SHADOW.with_borrow_mut(|s| {
        let (_, sh) = s.as_mut().filter(|(w, _)| *w == world.id())?;
        if !takes(sh, e, id, handed) {
            return None;
        }
        let p = class_of(world, &sh.prefabs, e)?;
        let speed = sh.speeds.get(&world.get::<Networkable>(e)?.prefab_id).copied();
        let start = Start { at: now as f32, t: f64::NEG_INFINITY, last: Map::new(), mind: Map::new() };
        // replay: vanilla's recorded WaitForNavMesh exit; else the navmesh is built
        let ready = sh.recs.entries.get(&id).and_then(|q| q.first()).map_or(now, |r| f64::from(r.tt));
        let (fsm, mut ls) = restore::build(world, e, p, speed, &start, &[], &mut sh.nav, ready)?;
        ls.ai = sh.ai.clone();
        let skips = sh.recs.skips.get(&id).cloned().unwrap_or_default();
        sh.animals.push(Animal { fsm, ls, traced: 0, from: now, skips, live: true, world_rand: true });
        Some(())
    });
    if built.is_none() {
        return false;
    }
    if handed {
        hand_over(world, id);
    }
    tracing::debug!("livestock {id}: fresh LivestockAnimalFSM, live{}", if handed { ", its pins dropped" } else { "" });
    join_queue(world, e);
    true
}

/// `f` with the world's draws lent to `a`'s host when they are its own (`world_rand`), under its
/// tag as `brain::frame`'s scope keys a brain's.
pub(super) fn with_world_rand<R>(world: &mut World, a: &mut Animal, f: impl FnOnce(&mut World, &mut Animal) -> R) -> R {
    if !a.world_rand {
        return f(world, a);
    }
    crate::rand::with_scope(world, Some(a.ls.id), |world| {
        let mut lent = crate::rand::lend::lend_detached(world);
        std::mem::swap(&mut a.ls.h.rand, &mut lent);
        let r = f(world, a);
        std::mem::swap(&mut a.ls.h.rand, &mut lent);
        crate::rand::lend::give_back_detached(world, lent);
        r
    })
}

/// Whether [`attach`] would take `e` (read-only, per frame: `scan::attachable`).
pub fn attachable(world: &World, e: Entity) -> bool {
    let Some((id, handed)) = eligible(world, e) else { return false };
    let wid = world.id();
    SHADOW.with_borrow(|s| match s.as_ref().filter(|(w, _)| *w == wid) {
        Some((_, sh)) => class_of(world, &sh.prefabs, e).is_some() && takes(sh, e, id, handed),
        None => TRIED.get() != Some(wid),
    })
}

/// Not the shadow's already; a handed-over one only without a window record (a spawn in it: the
/// recorded herd is the restoring shadow's, `rsf.livestock.live`).
fn takes(sh: &super::Shadow, e: Entity, id: u64, handed: bool) -> bool {
    !sh.animals.iter().any(|a| a.ls.entity == e) && !(handed && sh.recs.start.contains_key(&id))
}

/// A live livestock animal's net id, and whether it is pinned (then handed over).
fn eligible(world: &World, e: Entity) -> Option<(u64, bool)> {
    let id = world.get::<Networkable>(e).filter(|n| is_livestock(world, n.prefab_id))?.id.0;
    if world.get::<crate::combat::hurt::Combat>(e).is_some_and(|c| c.dead) {
        return None;
    }
    let pinned = crate::animal::puppet::holds(world, id) || herd_pinned(world, id);
    (!pinned || hands_over(world)).then_some((id, pinned))
}

/// `rsf.ai.live` with `rsf.livestock`: a pinned fresh animal runs live instead.
fn hands_over(world: &World) -> bool {
    let ai = &world.resource::<crate::config::ServerConfig>().ai;
    ai.live && ai.livestock.is_some()
}

/// Its FSM's outputs (live.rs `drop_pins`, for one animal): wire pins and herd state/flag pins.
// TODO(exact): its familiarity credits and grazes stay pinned (the pins don't name the grazer)
fn hand_over(world: &mut World, id: u64) {
    crate::animal::puppet::release(world, id);
    if let Some(mut p) = world.get_resource_mut::<crate::gather::pins::SpawnPins>() {
        let k = id.to_string();
        p.clocks.herd_state.remove(&k);
        p.clocks.herd_flag.remove(&k);
    }
}

fn is_livestock(world: &World, prefab_id: u32) -> bool {
    world.resource::<Prefabs>().get(prefab_id).is_some_and(|p| p.is("LivestockAnimal"))
}

/// The replay's herd pins step it (`livestock::herd`).
fn herd_pinned(world: &World, id: u64) -> bool {
    let k = id.to_string();
    world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.clocks.herd_state.contains_key(&k) || p.clocks.herd_flag.contains_key(&k))
}

/// The SHADOW for this world, opened on demand the first time.
fn opened(world: &World) -> bool {
    let id = world.id();
    if SHADOW.with_borrow(|s| s.as_ref().is_some_and(|(w, _)| *w == id)) {
        return true;
    }
    if TRIED.get() == Some(id) {
        return false;
    }
    TRIED.set(Some(id));
    let Some((sh, _)) = open::open(world, true) else { return false };
    SHADOW.with_borrow_mut(|s| *s = Some((id, sh)));
    true
}
