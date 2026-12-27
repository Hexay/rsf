//! The crafting level a workbench gives: `TriggerWorkbench` membership (the bench's trigger box
//! against the players' server colliders, as Unity's trigger does), `BasePlayer.currentCraftLevel`
//! with its 0.4–0.5 s cache, and `PlayerMetabolism.UpdateWorkbenchFlags`. Any entity whose prefab
//! is a `Workbench` counts — restored from the save or spawned at runtime.

use bevy_ecs::prelude::*;
use rsf_physics::layers::mask::SERVER_PLAYERS;
use rsf_physics::{Obb, QueryFilter, Volume, quat, v3};

use crate::deployable::farm::workbench_upgrades;
use crate::entity::bounds::{eyes_position, rotation_of, scale_of};
use crate::entity::net_cached::{net_cached, with_query};
use rustc_hash::FxHashSet;
use crate::entity::player::{Player, flags};
use crate::entity::{Networkable, Transform, guards, rpc};
use crate::net::Outbox;
use crate::physics::Physics;
use crate::truth::Prefabs;
use crate::truth::components::TriggerBox;

/// `BasePlayer.PlayerFlags.Workbench1..3`.
pub const WORKBENCH_FLAGS: [i32; 3] = [0x10_0000, 0x20_0000, 0x40_0000];
/// `StringPool.Get("RPC_SetActiveWorkbench")`.
pub const RPC_SET_ACTIVE_WORKBENCH: u32 = 765_105_157;

/// A player's workbench triggers and `currentCraftLevel` cache.
#[derive(Component, Debug, Default, Clone)]
pub struct CraftLevel {
    /// The benches whose `TriggerWorkbench` the player is inside (`BasePlayer.triggers`).
    pub triggers: Vec<Entity>,
    cached: f32,
    next_check: f32,
    bench: Option<Entity>,
    last_sent_bench: u64,
}

crate::default_fields!(CraftLevel, crate::entity::player::Player {
    "cachedCraftLevel" => |h| h.cached;
    "nextCheckTime" => |h| h.next_check;
    "_cachedWorkbench" => |h| h.bench;
});

/// The trigger boxes of dumps made before components.json carried `TriggerWorkbench` (read from
/// the client bundles' prefabs); a `task truth` re-run supersedes them.
fn known_trigger(prefab: u32) -> TriggerBox {
    let b = |cz: f32, sx: f32, sz: f32| TriggerBox {
        center: v3(-0.002_403_259_3, 1.086_211_4, cz),
        size: v3(sx, 2.115_569, sz),
        rotation: quat(0.0, 0.0, 0.0, 1.0),
    };
    match prefab {
        601_265_145 => b(0.801_168_9, 3.35, 2.354_434),
        2_764_275_075 => b(0.800_552_85, 3.45, 2.353_202),
        1_899_388_596 | 1_457_273_871 => b(0.581_613_5, 2.950_149_5, 1.915_323_3),
        _ => b(0.799_459_9, 3.35, 2.351_016),
    }
}

/// `Workbench.Workbenchlevel` of `e`'s prefab; `None` for anything that is not a workbench.
pub fn workbench_level(world: &World, e: Entity) -> Option<i32> {
    let net = world.get::<Networkable>(e)?;
    world
        .resource::<Prefabs>()
        .get(net.prefab_id)?
        .fields
        .workbench_level
}

/// The bench's trigger box in world space.
pub fn trigger_obb(world: &World, bench: Entity) -> Option<Obb> {
    let net = world.get::<Networkable>(bench)?;
    let info = world.resource::<Prefabs>().get(net.prefab_id)?;
    info.fields.workbench_level?;
    let tb = info
        .components
        .workbench_trigger
        .unwrap_or_else(|| known_trigger(net.prefab_id));
    let tb = workbench_upgrades::craft_trigger(world, bench, tb);
    let pos: rsf_physics::Vec3 = world.get::<Transform>(bench)?.position.into();
    let (rot, scale) = (rotation_of(world, bench), scale_of(world, bench));
    Some(Obb {
        center: pos + rot.rotate(tb.center.mul_elem(scale)),
        rotation: rot.mul_native(tb.rotation),
        half: tb.size.mul_elem(scale) * 0.5,
    })
}

/// Own `net_cached` slot (see its gotcha).
#[derive(PartialEq)]
struct BenchesKey;

/// Every workbench in the world with its trigger box.
fn benches(world: &mut World) -> Vec<(Entity, Obb)> {
    let set = net_cached(world, BenchesKey, |world| {
        with_query::<(Entity, &Networkable), (), _>(world, |q, world| {
            let Some(prefabs) = world.get_resource::<Prefabs>() else { return FxHashSet::default() };
            let mut bench = rustc_hash::FxHashMap::<u32, bool>::default();
            q.iter(world)
                .filter(|(_, n)| *bench.entry(n.prefab_id).or_insert_with(|| prefabs.get(n.prefab_id).is_some_and(|i| i.fields.workbench_level.is_some())))
                .map(|(e, _)| e)
                .collect::<FxHashSet<Entity>>()
        })
    });
    query_order(world, &set)
        .into_iter()
        .filter_map(|e| Some((e, trigger_obb(world, e)?)))
        .collect()
}

/// `set` (networkables all) in the order a `(Entity, &Networkable)` query walks them now; the
/// set is cached, its order is not (table rows move).
fn query_order(world: &mut World, set: &FxHashSet<Entity>) -> Vec<Entity> {
    let mut rows: Vec<_> = set
        .iter()
        .filter_map(|&e| world.entities().get_spawned(e).ok().map(|l| (l.table_id, l.table_row, e)))
        .collect();
    // a dense query walks one table's rows in order; tables' order is the query's own (private)
    if rows.len() == set.len() && rows.iter().all(|r| r.0 == rows[0].0) {
        rows.sort_unstable_by_key(|r| r.1.index());
        return rows.into_iter().map(|r| r.2).collect();
    }
    with_query::<(Entity, &Networkable), (), _>(world, |q, world| {
        let mut out = Vec::with_capacity(set.len());
        for (e, _) in q.iter(world) {
            if set.contains(&e) {
                out.push(e);
                if out.len() == set.len() {
                    break;
                }
            }
        }
        out
    })
}

/// port: TriggerWorkbench.OnEntityEnter — each Network run, the benches whose
/// trigger box overlaps a player's server colliders; a change runs `ForceUpdateWorkbenchFlags`.
/// port: TriggerWorkbench.OnEntityLeave
#[crate::probe::hit]
pub fn update_triggers(world: &mut World) {
    let benches = benches(world);
    let phys = world.resource::<Physics>().clone();
    let filter = QueryFilter::mask(SERVER_PLAYERS);
    let mut inside: Vec<(u64, Entity)> = Vec::new();
    for (bench, obb) in &benches {
        let mut refs = Vec::new();
        phys.world.trigger_overlap(&Volume::Box(*obb), &filter, &mut refs);
        for r in refs {
            if let Some((_, owner)) = phys.world.describe(r)
                && !inside.contains(&(owner, *bench))
            {
                inside.push((owner, *bench));
            }
        }
    }
    // A sleeper has no rigidbody, so no trigger sees it: `remove_from_triggers` took it out.
    let players: Vec<(Entity, u64)> = with_query::<(Entity, &Networkable, &Player), (), _>(world, |q, world| {
        q.iter(world).filter(|(.., p)| !p.has(flags::SLEEPING)).map(|(e, n, _)| (e, n.id.0)).collect()
    });
    for (player, id) in players {
        let now: Vec<Entity> = inside
            .iter()
            .filter(|(o, _)| *o == id)
            .map(|(_, b)| *b)
            .collect();
        set_triggers(world, player, now);
    }
}

fn set_triggers(world: &mut World, player: Entity, now: Vec<Entity>) {
    let mut st = world.get::<CraftLevel>(player).cloned().unwrap_or_default();
    if st.triggers == now {
        return;
    }
    crate::plugins::trigger_hooks::moved(world, crate::plugins::trigger_hooks::TriggerKind::Workbench, player, &st.triggers, &now);
    st.triggers = now;
    world.entity_mut(player).insert(st);
    force_update_workbench_flags(world, player);
}

/// `hurt::remove_from_triggers`'s workbench half (that fn carries the port tag): out of one bench after the other.
/// TODO(exact): vanilla leaves all triggers in the order they were entered, which decides whether the level is redrawn.
pub fn remove_from_triggers(world: &mut World, player: Entity) {
    while let Some([_, rest @ ..]) = world.get::<CraftLevel>(player).map(|c| &c.triggers[..]) {
        let rest = rest.to_vec();
        set_triggers(world, player, rest);
    }
}

/// A vector's player, whose `triggers` aren't recorded, stands in `bench`'s (`vector::hold`).
pub fn hold_in(world: &mut World, player: Entity, bench: Entity) {
    let mut st = world.get::<CraftLevel>(player).cloned().unwrap_or_default();
    st.triggers = vec![bench];
    world.entity_mut(player).insert(st);
}

const CRAFT_LEVEL: &str = "BasePlayer.get_currentCraftLevel";

/// port: BasePlayer.get_currentCraftLevel — the highest visible bench among the player's triggers,
/// re-evaluated at most every `Random.Range(0.4, 0.5)` s; of equal levels the one with more upgrades.
#[crate::probe::hit]
pub fn current_craft_level(world: &mut World, player: Entity) -> f32 {
    craft_level_in(world, player, CRAFT_LEVEL)
}

/// [`current_craft_level`] read inside the recorded call `site`, whose first draw is then the cache's.
pub fn craft_level_in(world: &mut World, player: Entity, site: &'static str) -> f32 {
    let site = if crate::rand::recorded(world, site) { site } else { CRAFT_LEVEL };
    let mut st = world.get::<CraftLevel>(player).cloned().unwrap_or_default();
    if st.triggers.is_empty() && !crate::entity::player_triggers::in_other_trigger(world, player) {
        if let Some(mut c) = world.get_mut::<CraftLevel>(player) {
            c.bench = None;
        }
        return 0.0;
    }
    let now = crate::sim::realtime(world);
    if st.next_check > now {
        return st.cached;
    }
    st.bench = None;
    st.next_check = now + crate::rand::range_as(world, site, CRAFT_LEVEL, 0.4, 0.5);
    let eyes = eyes_position(world, player);
    let (mut level, mut upgrades) = (0.0f32, -1);
    for &bench in &st.triggers {
        let Some(l) = world
            .get_entity(bench)
            .ok()
            .and_then(|_| workbench_level(world, bench))
        else {
            continue;
        };
        if !guards::is_visible_from(world, bench, eyes, f32::INFINITY) {
            continue;
        }
        let l = l as f32;
        if l < level {
            continue;
        }
        let count = workbench_upgrades::installed_upgrade_count(world, bench);
        if l > level || count > upgrades {
            (level, upgrades) = (l, count);
            st.bench = Some(bench);
        }
    }
    st.cached = level;
    world.entity_mut(player).insert(st);
    level
}

/// port: BasePlayer.GetCachedCraftLevelWorkbench
#[crate::probe::hit]
pub fn cached_bench(world: &World, player: Entity) -> Option<Entity> {
    world.get::<CraftLevel>(player).and_then(|c| c.bench)
}

/// port: PlayerMetabolism.ForceUpdateWorkbenchFlags — `InvalidateWorkbenchCache`, then
/// `UpdateWorkbenchFlags` (Workbench1..3 = the level, `SendActiveWorkbenchIfChanged`).
#[crate::probe::hit]
pub fn force_update_workbench_flags(world: &mut World, player: Entity) {
    if let Some(mut c) = world.get_mut::<CraftLevel>(player) {
        c.next_check = 0.0;
    }
    if world.get::<Player>(player).is_some() {
        crate::emit::live::player::update_workbench_flags(world, player);
    }
}

/// port: BasePlayer.SendActiveWorkbenchIfChanged — `RPC_SetActiveWorkbench(NetworkableId)`.
#[crate::probe::hit]
pub(crate) fn send_active_workbench_if_changed(world: &mut World, player: Entity) {
    let owner = world.get::<Player>(player).and_then(|p| p.owner);
    let bench = cached_bench(world, player)
        .and_then(|b| world.get::<Networkable>(b))
        .map_or(0, |n| n.id.0);
    let Some(net) = world.get::<Networkable>(player).map(|n| n.id) else {
        return;
    };
    let Some(mut c) = world.get_mut::<CraftLevel>(player) else {
        return;
    };
    if c.last_sent_bench == bench {
        return;
    }
    c.last_sent_bench = bench;
    if let Some(conn) = owner {
        let mut out = world.resource_mut::<Outbox>();
        rpc::client_rpc(
            &mut out,
            conn,
            net,
            RPC_SET_ACTIVE_WORKBENCH,
            bench.to_le_bytes().to_vec(),
        );
    }
}
