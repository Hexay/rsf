//! `rsf.dumpev`: tools/tap ScenarioEvents.cs's `[rsf-tap] ev` lines for ours' event entities, in
//! net id order: pose and rotation bits, flags; a plane's path state, a crate's `isLootable` and
//! loot (`shortname:amount` by slot), a bot player's health and lifestate.

use bevy_ecs::prelude::*;

use super::cargo_plane::CargoPlane;
use super::supply_drop::SupplyDrop;
use crate::entity::Networkable;

const TYPES: [&str; 23] = [
    "CargoPlane", "SupplyDrop", "SupplySignal", "PatrolHelicopter", "LockedByEntCrate", "HelicopterDebris", "FireBall", "BasePlayer",
    "TimedExplosive", "FlameExplosive", "BoxStorage", "CargoShip", "CH47HelicopterAIController", "BradleyAPC", "ServerGib", "F15",
    "DieselEngine", "ExcavatorArm", "ExcavatorOutputPile", "HarborCraneContainerPickup", "CargoShipContainer", "GunTrap", "FlameTurret",
];

/// Every dump's lines, kept when present (the events world check).
#[derive(Resource, Debug, Default)]
pub struct Dumps(pub Vec<Vec<String>>);

/// With this resource `rsf.dumpev` waits for the frame's NPC thinks: the tap dumps in
/// ServerMgr.Update's postfix, after AIThinkManager's queue (the crew check: a mount at the dump's
/// frame). Only there: ours' systems between the scenario and the thinks aren't all in
/// ServerMgr.Update, and deferring every check's dumps loses 5 of them.
#[derive(Resource, Debug, Default)]
pub struct AfterThinks(u32);

pub fn request(w: &mut World) -> String {
    match w.get_resource_mut::<AfterThinks>() {
        Some(mut p) => {
            p.0 += 1;
            "after the thinks".into()
        }
        None => dump(w).to_string(),
    }
}

/// The frame's requested dumps, after `npc::brain::frame`.
pub fn late(w: &mut World) {
    let n = w.get_resource_mut::<AfterThinks>().map_or(0, |mut p| std::mem::take(&mut p.0));
    for _ in 0..n {
        let lines = dump(w);
        tracing::info!("scenario late: rsf.dumpev {lines}");
    }
}

fn bits(v: f32) -> String {
    format!("0x{:08x}", v.to_bits())
}

fn py_bool(b: bool) -> String {
    if b { "True" } else { "False" }.into()
}

pub(super) fn loot(w: &World, e: Entity) -> String {
    let defs = w.resource::<crate::truth::ItemDefinitions>();
    w.get::<crate::loot::LootInventory>(e).map_or(String::new(), |inv| {
        let mut it: Vec<_> = inv.0.items.iter().collect();
        it.sort_by_key(|i| i.position);
        it.iter().map(|i| format!("{}:{}", defs.get(i.itemid).map_or("?", |d| d.shortname.as_str()), i.amount)).collect::<Vec<_>>().join(",")
    })
}

/// A ship's crate or NPC, or a CH47's NPC: dumped by local pose.
fn rider(w: &World, e: Entity) -> Option<Vec<String>> {
    super::cargo::dump::rider(w, e).or_else(|| super::ch47::dump::rider(w, e))
}

/// The dump's lines (after `[rsf-tap] ev `), logged and kept in `Dumps`. A hackable crate only
/// when dropped (a CH47's): the tap lists every one, the world check keeps vanilla's dropped ones.
pub fn dump(w: &mut World) -> usize {
    let mut es: Vec<(u64, Entity, String)> = w
        .query::<(Entity, &Networkable)>()
        .iter(w)
        .filter_map(|(e, n)| {
            let ty = w.resource::<crate::truth::Prefabs>().get(n.prefab_id)?.type_name.clone();
            let dropped = crate::loot::hackable::dump_state(w, e).is_some_and(|s| s.1);
            (TYPES.contains(&ty.as_str()) || dropped || rider(w, e).is_some()).then_some((n.id.0, e, ty))
        })
        .collect();
    es.sort_unstable_by_key(|x| x.0);
    let mut lines = Vec::new();
    for (id, e, ty) in es {
        if let Some(r) = rider(w, e) {
            let line = format!("{id} {ty} {}", r.join(" "));
            tracing::info!("[rsf-tap] ev {line}");
            lines.push(line);
            continue;
        }
        let (p, r) = match w.get::<crate::events::cargo::crane::container::Container>(e) {
            Some(_) => crate::events::cargo::crane::container::pose(w, e),
            None => (crate::entity::bounds::position(w, e).unwrap_or_default(), crate::entity::bounds::rotation_of(w, e)),
        };
        let fl = w.get::<crate::weapons::world_object::EntityFlags>(e).map_or_else(|| crate::deployable::ctx::flags(w, e), |f| f.0);
        let mut v: Vec<String> = vec![id.to_string(), ty];
        v.extend([p.x, p.y, p.z, r.x, r.y, r.z, r.w].map(bits));
        v.push(fl.to_string());
        if let Some(c) = w.get::<CargoPlane>(e) {
            let d = c.drop_position;
            v.extend([bits(c.seconds_to_take), bits(c.seconds_taken), py_bool(c.dropped), bits(d.x), bits(d.y), bits(d.z)]);
        }
        if let Some(d) = w.get::<SupplyDrop>(e) {
            v.extend([py_bool(d.lootable), loot(w, e)]);
        }
        if v[1] == "LockedByEntCrate" {
            v.push(loot(w, e));
        }
        if let Some(h) = w.get::<super::heli::PatrolHeli>(e) {
            v.push(super::heli::dump::tokens(w, e, h));
        }
        if let Some(h) = w.get::<super::ch47::Ch47>(e) {
            v.push(super::ch47::dump::tokens(h));
        }
        if let Some(c) = super::ch47::dump::hackable(w, e).filter(|_| v[1] == "HackableLockedCrate") {
            v.extend(c);
        }
        if let Some(s) = w.get::<super::cargo::CargoShip>(e) {
            v.push(super::cargo::dump::tokens(w, e, s));
        }
        if let Some(c) = w.get::<super::cargo::crane::Crane>(e) {
            v.push(super::cargo::crane::dump::crane(c));
        }
        if v[1] == "CargoShipContainer" {
            v.push(super::cargo::crane::dump::container(w, e));
        }
        if let Some(b) = w.get::<super::bradley::Bradley>(e) {
            v.push(super::bradley::dump::tokens(w, e, b));
        }
        if let Some(j) = w.get::<super::f15::F15>(e) {
            v.push(super::f15::dump_tokens(j));
        }
        if let Some(g) = w.get::<crate::deployable::excavator::Engine>(e) {
            v.extend([bits(g.cached_fuel_time), loot(w, e)]);
        }
        if v[1] == "ExcavatorOutputPile" {
            v.push(loot(w, e));
        }
        if let Some(a) = w.get::<crate::deployable::excavator::Arm>(e) {
            let pending: Vec<String> = a.pending.iter().flatten().map(|&p| bits(p)).collect();
            v.extend([bits(a.moved_amount), bits(a.current_turn_throttle), a.resource_mining_index.to_string(), pending.join(",")]);
        }
        if v[1] == "BasePlayer" {
            v.extend([bits(crate::combat::state::health(w, e)), i32::from(crate::combat::state::is_dead(w, e)).to_string()]);
        }
        if v[1] == "BoxStorage" {
            v.push(bits(crate::combat::state::health(w, e)));
        }
        if v[1] == "GunTrap" {
            v.push(super::turret_dump::gun_trap(w, e));
        }
        if v[1] == "FlameTurret" {
            v.push(super::turret_dump::flame(w, e));
        }
        let line = v.join(" ");
        tracing::info!("[rsf-tap] ev {line}");
        lines.push(line);
    }
    for line in crate::spawn_group::puzzle_scenario::dump_lines(w).into_iter().chain(crate::deep_sea_dump::dump_lines(w)) {
        tracing::info!("[rsf-tap] ev {line}");
        lines.push(line);
    }
    let n = lines.len();
    if let Some(mut d) = w.get_resource_mut::<Dumps>() {
        d.0.push(lines);
    }
    n
}
