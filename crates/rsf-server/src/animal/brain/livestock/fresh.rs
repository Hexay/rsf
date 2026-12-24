//! A livestock animal no window record restores (a spawn; on a server, every one): its
//! `LivestockAnimalFSM` from `InitShared`, live from its first tick, its draws the world's. In a
//! replay, a puppet stays pinned, and so does every animal of a capture that records the herd.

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
    let Some(id) = build(world, e) else { return false };
    tracing::debug!("livestock {id}: fresh LivestockAnimalFSM, live");
    join_queue(world, e);
    true
}

/// [`attach`] without its queue: `e`'s net id, once it has an FSM.
pub(super) fn build(world: &World, e: Entity) -> Option<u64> {
    let id = eligible(world, e)?;
    if !opened(world) {
        return None;
    }
    let now = crate::clocks::vanilla::time(world);
    SHADOW.with_borrow_mut(|s| {
        let (_, sh) = s.as_mut().filter(|(w, _)| *w == world.id())?;
        if sh.animals.iter().any(|a| a.ls.entity == e) {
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
        Some(id)
    })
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

/// Whether the herd has live FSMs and a navmesh to walk to food on (`clocks::needs`).
pub fn walks(world: &World) -> bool {
    SHADOW.with_borrow(|s| s.as_ref().is_some_and(|(w, sh)| *w == world.id() && sh.nav.is_some() && sh.animals.iter().any(|a| a.live)))
}

/// Whether [`attach`] would take `e` (read-only, per frame: `scan::attachable`).
pub fn attachable(world: &World, e: Entity) -> bool {
    if eligible(world, e).is_none() {
        return false;
    }
    let id = world.id();
    SHADOW.with_borrow(|s| match s.as_ref().filter(|(w, _)| *w == id) {
        Some((_, sh)) => class_of(world, &sh.prefabs, e).is_some() && !sh.animals.iter().any(|a| a.ls.entity == e),
        None => TRIED.get() != Some(id),
    })
}

/// A live, unpinned livestock animal's net id.
fn eligible(world: &World, e: Entity) -> Option<u64> {
    let id = world.get::<Networkable>(e).filter(|n| is_livestock(world, n.prefab_id))?.id.0;
    if world.get::<crate::combat::hurt::Combat>(e).is_some_and(|c| c.dead) {
        return None;
    }
    let pinned = crate::animal::puppet::holds(world, id) || herd_recorded(world);
    (!pinned).then_some(id)
}

fn is_livestock(world: &World, prefab_id: u32) -> bool {
    world.resource::<Prefabs>().get(prefab_id).is_some_and(|p| p.is("LivestockAnimal"))
}

/// The replay records the herd (HerdTap): its pins step each animal (`livestock::herd`), and one
/// with no state or flag change is vanilla's FSM held in one state all window, mid-run and unknown,
/// which a fresh FSM can't be (ai10-critters sheep 12685 grazed in ours).
fn herd_recorded(world: &World) -> bool {
    world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| !p.clocks.herd_state.is_empty() || !p.clocks.herd_flag.is_empty())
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
