//! `FlameThrower.FlameTick`: fuel, a network update, heat along the owner's body ray, a fireball
//! where the flame lands, condition.

use bevy_ecs::prelude::*;
use rsf_physics::QueryFilter;
use rsf_physics::Vec3 as PVec3;

use super::{FlameThrower, TICK_RATE, fields, infinite, reduce_ammo, set_flame_state};
use crate::entity::bounds::eyes_position;
use crate::entity::held::{owner_item_lose_condition, owner_player};
use crate::entity::invoke::{Invoke, repeat_in};
use crate::entity::NetworkDirty;
use crate::physics::Physics;
use crate::sim::SimTime;
use crate::truth::Prefabs;
use crate::truth::flamethrower::FlameThrowerFields;
use crate::weapons::fireball::{FireBall, spawn_fireball, take_pin};
use crate::weapons::radius_damage::{RadiusDamage, radius_damage};

const CAST_MASK: i32 = 1_218_652_417;
/// The first `RadiusDamage`'s layers; a non-NPC owner adds 0x800.
const DAMAGE_MASK: i32 = 2_146_305;
const PLAYER_MASK: i32 = 133_376;
const FIREBALL_MASK: i32 = 1_084_293_377;

/// port: FlameThrower.FlameTick (the repeating invoke, `at` its due time) — no owner: nothing,
/// but it keeps ticking.
#[crate::probe::hit]
pub fn flame_tick(world: &mut World, w: Entity, at: f32) {
    let next = at + TICK_RATE - world.resource::<SimTime>().seconds();
    repeat_in(world, w,Invoke::FlameTick, next);
    let now = crate::sim::realtime(world);
    let Some(mut s) = world.get_mut::<FlameThrower>(w) else { return };
    let own = now - s.last_flame_tick;
    s.last_flame_tick = now;
    let (Some(owner), Some(f)) = (owner_player(world, w), fields(world, w)) else { return };
    let npc = crate::npc::is(world, owner);
    // the record is the step the tick's item wore by, which an NPC's or an endless one never does
    let recorded = if npc || infinite(world, w) { None } else { crate::clocks::reads::flame_step(world) };
    let dt = recorded.unwrap_or(own);
    crate::animal::brain::fire::move_entity(world, w);
    reduce_ammo(world, w, &f, dt);
    world.entity_mut(w).insert(NetworkDirty);
    let origin = eyes_position(world, owner);
    let dir = crate::combat::player::body_forward(world, owner);
    let hit = world
        .resource::<Physics>()
        .world
        .spherecast(origin, dir, 0.3, f.flame_range, &QueryFilter::mask(CAST_MASK).with_triggers());
    let point = hit.as_ref().map_or(origin + dir * f.flame_range, |h| h.point);
    tracing::trace!(target: "rsf_server::weapons", "flame tick f{} origin {origin:?} dir {dir:?} hit {:?}", world.resource::<SimTime>().frame, hit.as_ref().map(|h| (h.distance, h.owner, h.layer)));
    heat(world, owner, w, &f, point - dir * 0.1, dt, npc);
    if let Some(h) = hit.filter(|h| h.distance > 1.1) {
        let due = world.get::<FlameThrower>(w).is_some_and(|s| now >= s.next_flame_time);
        if due {
            if let Some(mut s) = world.get_mut::<FlameThrower>(w) {
                s.next_flame_time = now + if npc { 0.25 } else { 0.45 };
            }
            fireball(world, owner, w, &f, h.point - dir * 0.25, npc);
        }
    }
    if super::ammo(world, w) == Some(0) {
        set_flame_state(world, w, false);
    }
    if !infinite(world, w) && !npc {
        owner_item_lose_condition(world, w, dt);
    }
}

/// The two `RadiusDamage`s: `damagePerSec[0]` scaled by the tick (and an NPC owner's
/// `npcDamageScale`), then by `playerDamageMultiplier` on the player layers; the owner spared,
/// extended line of sight.
fn heat(world: &mut World, owner: Entity, w: Entity, f: &FlameThrowerFields, pos: PVec3, dt: f32, npc: bool) {
    let scale = if npc { npc_damage_scale(world, w) } else { 1.0 };
    let mut damage = f.damage_per_sec.clone();
    if let Some(d) = damage.first_mut() {
        d.1 = d.1 * dt * scale;
    }
    let mut p = RadiusDamage {
        attacker: Some(owner),
        weapon: Some(w),
        pos,
        min_radius: f.flame_radius * 0.5,
        radius: f.flame_radius,
        damage: damage.clone(),
        layers: if npc { DAMAGE_MASK } else { DAMAGE_MASK | 0x800 },
        extended_los: true,
        ignore_attacking_player: true,
        ..Default::default()
    };
    radius_damage(world, &p);
    if let Some(d) = p.damage.first_mut() {
        d.1 *= f.player_damage_multiplier;
    }
    p.layers = PLAYER_MASK;
    radius_damage(world, &p);
}

/// `AttackEntity.npcDamageScale`.
fn npc_damage_scale(world: &World, w: Entity) -> f32 {
    world.get::<crate::entity::Networkable>(w).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)?.fields.npc.ai_attack).map_or(1.0, |a| a.npc_damage_scale)
}

/// A fireball just short of where the flame lands, lifted 0.2 m when that point is blocked and
/// the lift is clear; `creatorEntity` the owner. A recorded fireball spawned there is its pin;
/// pinned, ours spawns no other. An NPC owner's ignores NPCs.
fn fireball(world: &mut World, owner: Entity, w: Entity, f: &FlameThrowerFields, mut at: PVec3, npc: bool) {
    let game = world.resource::<Physics>().game();
    let up = at + rsf_physics::v3(0.0, 0.2, 0.0);
    let mut clear = !game.check_sphere_global(at, 0.1, FIREBALL_MASK);
    if !clear && game.line_of_sight(at, up, FIREBALL_MASK, 0.0, 0.0, None) {
        at = up;
        clear = !game.check_sphere_global(at, 0.1, FIREBALL_MASK);
    }
    let prefab = f.fireball_prefab.as_deref().and_then(|p| world.resource::<Prefabs>().id_of(p));
    let (true, Some(prefab)) = (clear, prefab) else { return };
    let pinned = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.fireballs.is_some());
    let pin = take_pin(world, at);
    if pinned && pin.is_none() {
        return;
    }
    let Some(e) = spawn_fireball(world, prefab, at, pin) else { return };
    tracing::debug!(target: "rsf_server::npc", "flame fireball f{} at {at:?}", world.resource::<SimTime>().frame);
    if let Some(mut fb) = world.get_mut::<FireBall>(e) {
        fb.creator = Some(owner);
        if npc {
            fb.ignore_npcs();
        }
    }
    crate::plugins::event_hooks::pair(world, rsf_plugins::Hook::OnFlameThrowerBurn, w, e);
}
