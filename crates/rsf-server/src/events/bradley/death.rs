//! The Bradley's damage and death: `OnAttacked`/`Hurt` (scientists can't hurt it; a player
//! attacker becomes a target), `OnHealthChanged`'s flags, `DoHealing`, `OnDied` (marker, gibs,
//! fireballs, crates locked by a fireball), `BuildingCheck`.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use super::data::BradleyData;
use super::{Bradley, UP, wide};
use crate::base::flags;
use crate::combat::hit::HitInfo;
use crate::math::unity;

const ON_DIED: &str = "BradleyAPC.OnDied";

/// `MaxHealth()`: the prefab's `startHealth`.
pub(super) fn max_health(world: &World, e: Entity) -> f32 {
    crate::events::raw_field(world, e, "startHealth").and_then(|v| v.as_f64()).map_or(1000.0, |v| v as f32)
}

/// port: BradleyAPC.OnHealthChanged — Reserved2 at ≤ 75 %, Reserved3 under 40 %.
#[crate::probe::hit]
fn on_health_changed(world: &mut World, e: Entity) {
    let frac = (wide(crate::combat::state::health(world, e)) / wide(max_health(world, e))) as f32;
    flags::set(world, e, flags::RESERVED2, frac <= 0.75);
    flags::set(world, e, flags::RESERVED3, frac < 0.4);
}

/// port: BradleyAPC.Hurt — ignored when a scientist is the initiator; else `BaseCombatEntity.Hurt`.
#[crate::probe::hit]
pub fn hurt(world: &mut World, e: Entity, info: &mut HitInfo) -> Option<Entity> {
    if info.initiator.is_some_and(|i| crate::events::is(world, i, "ScientistNPC")) {
        return None;
    }
    let before = crate::combat::state::health(world, e);
    let out = crate::combat::structure::hurt(world, e, info).killed(e);
    if crate::combat::state::health(world, e) != before && world.get_entity(e).is_ok() {
        on_health_changed(world, e);
    }
    out
}

/// port: BradleyAPC.OnAttacked — `BaseCombatEntity.OnAttacked` (hit notify, `Hurt`, death); alive,
/// a player initiator (not a scientist) may deploy the scientists and becomes a target with the
/// hit's total damage.
#[crate::probe::hit]
pub fn on_attacked(world: &mut World, e: Entity, info: &mut HitInfo) {
    if !crate::combat::state::is_dead(world, e) {
        crate::combat::hurt::do_hit_notify(world, e, info);
    }
    hurt_or_die(world, e, info);
    if world.get::<Bradley>(e).is_none() {
        return;
    }
    let Some(p) = info.initiator.filter(|&p| world.get::<crate::entity::player::Player>(p).is_some()) else { return };
    if crate::events::is(world, p, "ScientistNPC") || crate::combat::state::is_dead(world, e) {
        return;
    }
    super::scientists::try_spawn_scientists(world, e, p);
    let total = info.damage_types.total();
    let at = info.point_start;
    super::with_bradley(world, e, |w, b| super::targets::add_or_update_target(w, b, p, at, total));
}

/// port: BradleyAPC.DoHealing — `max / 300 × fixedDeltaTime` once 600 s unattacked.
#[crate::probe::hit]
pub fn do_healing(world: &mut World, e: Entity, b: &mut Bradley) {
    if crate::combat::hurt::seconds_since_attacked(world, e) <= 600.0 {
        return;
    }
    let (h, max) = (crate::combat::state::health(world, e), max_health(world, e));
    if h < max {
        let amount = (wide(max) / 300.0 * wide(crate::item_physics::FIXED_DT)) as f32;
        crate::combat::hurt::set_health(world, e, h.min(max) + amount.min(max - h));
        crate::entity::network::send_network_update(world, e);
        on_health_changed(world, e);
    }
    let _ = b;
}

/// port: BradleyAPC.BuildingCheck — barricades and constructables in the hull's bounds are gibbed
/// [approximated: a sphere around the bounds instead of the oriented box].
#[crate::probe::hit]
pub fn building_check(world: &mut World, e: Entity) {
    let Some(b) = world.get::<Bradley>(e) else { return };
    let d = world.resource::<BradleyData>();
    let centre = b.pos + unity::rotate(b.rot, d.center);
    let r = unity::magnitude(d.extents);
    for x in crate::weapons::explosive::radius::vis_entities(world, centre, r, 256) {
        let kind = crate::events::is(world, x, "Barricade") || crate::events::is(world, x, "ConstructableEntity");
        if kind && !crate::combat::state::is_dead(world, x) {
            crate::entity::kill::kill_mode(world, x, rsf_net::DestroyMode::GIB);
        }
    }
}

fn sphere(world: &mut World) -> PVec3 {
    let [x, y, z] = crate::rand::on_unit_sphere(world, ON_DIED);
    v3(x, y, z)
}

/// `Hurt`, then `OnDied` when it kills.
pub fn hurt_or_die(world: &mut World, e: Entity, info: &mut HitInfo) {
    if let Some(dead) = hurt(world, e, info) {
        on_died(world, dead, info);
    }
}

/// port: BradleyAPC.OnDied — the debris marker, the explosion effect, server gibs (no inherited
/// velocity), 12 − `maxCratesToSpawn` fireballs flung from 1.5 m up, the crates 2–3 m out (flat
/// directions) each locked by a fireball, the killer's clan score; then the kill.
/// TODO(exact): the marker's SetDuration(10 min)
#[crate::probe::hit]
pub fn on_died(world: &mut World, e: Entity, info: &HitInfo) {
    let Some(mut b) = world.get::<Bradley>(e).cloned() else { return };
    super::pins::death_pose(world, e, &mut b);
    let d = world.resource::<BradleyData>();
    let (marker, fire_path, crate_path, gib_path, gibs) = (d.s("debrisFieldMarker"), d.s("fireBall"), d.s("crateToDrop"), d.s("servergibs"), d.gibs.clone());
    let (max_crates, explosion) = (d.i("maxCratesToSpawn", 3), d.s("explosionEffect"));
    if !marker.is_empty() {
        crate::events::spawn(world, &marker, b.pos.into());
    }
    let eye = super::turret::world_position(world, &b, "mainTurretEyePos");
    crate::weapons::effects::run_broadcast(world, &explosion, eye, UP);
    let group = crate::events::heli::wreck::create_gibs_from(world, &gib_path, &gibs, b.pos, b.rot, PVec3::ZERO);
    let fireball = world.resource::<crate::truth::Prefabs>().id_of(&fire_path);
    for _ in 0..12 - max_crates {
        let s = sphere(world);
        let at = b.pos + v3(0.0, 1.5, 0.0) + s * crate::rand::range(world, ON_DIED, -4.0, 4.0);
        let f = fireball.and_then(|id| crate::weapons::fireball::spawn_fireball(world, id, at, None));
        let v = s * crate::rand::range(world, ON_DIED, 3.0, 10.0);
        if let Some(f) = f {
            // Physics.IgnoreCollision(fireball, gib) for every gib
            world.entity_mut(f).insert(crate::item_physics::gib::IgnoresGibs(group));
            crate::item_physics::launch(world, f, v);
        }
    }
    let load = crate::events::heli::wreck::CrateDrop { site: ON_DIED, died: e, path: crate_path, fireball, inherit: PVec3::ZERO, gibs: group };
    for _ in 0..max_crates {
        let s = sphere(world);
        let s = unity::normalized_v(v3(s.x, 0.0, s.z));
        load.drop(world, b.pos, s);
    }
    super::scientists::kill_spawned_scientists(world, e);
    if let Some(p) = info.initiator.filter(|&p| world.get::<crate::entity::player::Player>(p).is_some()) {
        crate::clans::score::add_clan_score(world, p, crate::clans::score::DESTROYED_BRADLEY);
    }
    crate::entity::kill::kill_mode(world, e, rsf_net::DestroyMode::GIB);
}
