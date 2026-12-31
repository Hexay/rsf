//! A junk pile's end on `InvokeHandler`: `TimeOut`, `CheckEmpty` and `KillIfOnSleepingBag`
//! (`junk::server_init` queues them), then `populate::junkpile`'s sink. A pinned replay has no
//! handler: its piles sink when vanilla's did (`gather::pins`).

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use super::{Live, SpawnGroups, npc, spawn};
use crate::conn::convars;
use crate::deployable::small::junk_port::{self, JunkEffect, JunkInvoke, JunkKind, JunkPileState, ResetBehavior, SpawnGroupView};
use crate::entity::close_connections::has_close_connections;
use crate::entity::invoke_handler::{cancel_invoke, invoke_randomized};
use crate::entity::net_cached::{put_slot, take_slot};
use crate::entity::{NetId, Networkable, Transform, kill};
use crate::math::Vec3;
use crate::truth::Prefabs;

pub const TIME_OUT: &str = "JunkPile.TimeOut";
pub const CHECK_EMPTY: &str = "JunkPile.CheckEmpty";
pub const ON_BAG: &str = "JunkPile.KillIfOnSleepingBag";

/// `isSinking` and `timeWantingDespawn` of the piles that have them set (a `net_cached` slot).
#[derive(Default)]
struct Piles(HashMap<NetId, JunkPileState>);

pub(super) fn is_sinking(world: &mut World, pile: NetId) -> bool {
    let piles = take_slot::<Piles>(world);
    let sinking = piles.0.get(&pile).is_some_and(|s| s.is_sinking);
    put_slot(world, piles);
    sinking
}

pub fn run_method(world: &mut World, e: Entity, method: &str) -> bool {
    match method {
        TIME_OUT => time_out(world, e),
        CHECK_EMPTY => check_empty(world, e),
        ON_BAG => kill_if_on_sleeping_bag(world, e),
        _ => return false,
    }
    true
}

pub(super) fn pile(world: &World, e: Entity) -> Option<(NetId, u32, JunkKind, Vec3)> {
    let net = world.get::<Networkable>(e)?;
    let info = world.resource::<Prefabs>().get(net.prefab_id).filter(|i| i.is("JunkPile"))?;
    let kind = if info.is("DiveSite") {
        JunkKind::DiveSite
    } else if info.is("JunkPileWater") {
        JunkKind::JunkPileWater
    } else {
        JunkKind::JunkPile
    };
    Some((net.id, net.prefab_id, kind, world.get::<Transform>(e)?.position))
}

/// The pile's live groups: `spawngroups` in its order, and `NPCSpawn`.
fn groups(world: &World, e: Entity, prefab: u32) -> (Vec<usize>, Option<usize>) {
    let Some(s) = world.get_resource::<SpawnGroups>() else { return Default::default() };
    let Some(d) = s.dwellings.get(&prefab) else { return Default::default() };
    let own = owned(s, e);
    (d.spawn_groups.iter().filter_map(|&g| own.get(g).copied()).collect(), d.npc_spawner.and_then(|g| own.get(g).copied()))
}

fn owned(s: &SpawnGroups, e: Entity) -> Vec<usize> {
    s.live.iter().enumerate().filter(|(_, l)| l.owner == Some(e)).map(|(i, _)| i).collect()
}

fn view(world: &World, l: &Live) -> SpawnGroupView {
    SpawnGroupView {
        reset_behavior: match l.def.reset_behavior.as_str() {
            "Exclude" => ResetBehavior::Exclude,
            "Include" => ResetBehavior::Include,
            _ => ResetBehavior::Default,
        },
        contains_npcs: super::group_port::does_group_contain_npcs(world, &l.def),
        objects_removed: l.objects_removed,
        current_population: l.spawned.len() as i32,
        instances_looted: l.spawned.iter().any(|&(e, _)| world.get::<crate::base::storage::HasBeenLooted>(e).is_some()),
    }
}

fn time_out(world: &mut World, e: Entity) {
    let Some((_, _, kind, at)) = pile(world, e) else { return };
    let effects = junk_port::time_out(kind, |r| has_close_connections(world, at, r));
    apply(world, e, effects);
}

fn check_empty(world: &mut World, e: Entity) {
    let Some((id, prefab, kind, at)) = pile(world, e) else { return };
    let (own, npc) = groups(world, e, prefab);
    let live = |i: usize| &world.resource::<SpawnGroups>().live[i];
    let views: Vec<_> = own.iter().map(|&g| view(world, live(g))).collect();
    let npcs = npc.map(|g| live(g).spawned.len() as i32);
    let mut piles = take_slot::<Piles>(world);
    let state = piles.0.entry(id).or_insert_with(|| JunkPileState::new(kind));
    let effects = junk_port::check_empty(state, &views, npcs, |r| has_close_connections(world, at, r));
    if state.time_wanting_despawn == 0.0 && !state.is_sinking {
        piles.0.remove(&id);
    }
    put_slot(world, piles);
    apply(world, e, effects);
}

fn kill_if_on_sleeping_bag(world: &mut World, e: Entity) {
    let Some((_, _, _, at)) = pile(world, e) else { return };
    let radius = convars::float(world, "junkpile.destroyifspawnonsleepingbagdistance", junk_port::DESTROY_IF_SPAWN_ON_SLEEPING_BAG_DISTANCE);
    let bag = |e: &Entity| world.get::<Networkable>(*e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|i| i.is("SleepingBag"));
    let bags = crate::weapons::explosive::radius::vis_entities(world, rsf_physics::v3(at.x, at.y, at.z), radius, junk_port::SLEEPING_BAG_MASK).iter().filter(|e| bag(e)).count();
    let effects = junk_port::kill_if_on_sleeping_bag(bags);
    apply(world, e, effects);
}

pub(super) fn apply(world: &mut World, e: Entity, effects: Vec<JunkEffect>) {
    for effect in effects {
        match effect {
            JunkEffect::Invoke { what: JunkInvoke::TimeOut, delay } => invoke_randomized(world, e, TIME_OUT, delay, -1.0, 0.0),
            JunkEffect::CancelInvoke(JunkInvoke::CheckEmpty) => cancel_invoke(world, e, CHECK_EMPTY),
            JunkEffect::SinkAndDestroy => sink_and_destroy(world, e),
            JunkEffect::ClearSpawnGroups => clear_groups(world, e),
            JunkEffect::Kill => kill::kill(world, e),
            _ => {}
        }
    }
}

fn clear_groups(world: &mut World, e: Entity) {
    let Some((_, prefab, ..)) = pile(world, e) else { return };
    for g in groups(world, e, prefab).0 {
        spawn::clear(world, g);
    }
}

fn sink_and_destroy(world: &mut World, e: Entity) {
    let Some((id, prefab, kind, _)) = pile(world, e) else { return };
    let npc = groups(world, e, prefab).1;
    crate::populate::junkpile::sink_and_destroy(world, e, |w| clear_groups(w, e), |w| {
        if let Some(g) = npc {
            spawn::clear(w, g);
        }
    });
    let mut piles = take_slot::<Piles>(world);
    piles.0.entry(id).or_insert_with(|| JunkPileState::new(kind)).is_sinking = true;
    put_slot(world, piles);
}

/// The pile's half of its GameObject's end: its groups' OnDestroy. A scientist it still has lives on.
pub(super) fn on_destroy(world: &mut World, e: Entity) {
    let Some((id, ..)) = pile(world, e) else { return };
    let mut piles = take_slot::<Piles>(world);
    piles.0.remove(&id);
    put_slot(world, piles);
    let Some(s) = world.get_resource::<SpawnGroups>() else { return };
    let own = owned(s, e);
    npc::destroy_groups(world, &own);
    for g in own {
        let l = &mut world.resource_mut::<SpawnGroups>().live[g];
        l.owner = None;
        // indices stay valid for the others; a dead group nothing refers to keeps no data
        if l.spawned.is_empty() {
            (l.def.points, l.def.prefabs, l.free) = Default::default();
        }
    }
}
