//! Fireballs a botfarm window inherits or vanilla's physics moved (rsf.pins `saved_fireballs`,
//! `fireball_spreads`, read off the recording by tools/replay `fire_saved`): the save holds
//! burning fireballs whose `Think` grid and `Extinguish` were set before it was taken, and a
//! `TryToSpread` child flies by PhysX to where it rests. Unpinned, a restored fireball runs
//! `ServerInit` again, as vanilla's own load does.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use serde::Deserialize;

use super::fireball::{FireBall, rolled, spawn_fireball};
use super::world_object::EntityFlags;
use crate::entity::{Networkable, Transform};
use crate::gather::pins::{FirePin, SpawnPins};
use crate::persist::load::SavedRecord;
use crate::truth::Prefabs;

/// A fireball of the window's save: one of its `Think`s and its `Extinguish`, pins'-clock seconds.
#[derive(Deserialize, Debug, Clone, Copy)]
pub struct SavedFire {
    pub uid: u64,
    #[serde(default)]
    pub think: Option<f64>,
    #[serde(default)]
    pub die: Option<f64>,
}

/// A fireball vanilla spawned with no impact of ours to match: a `TryToSpread` child.
#[derive(Deserialize, Debug, Clone, Copy)]
pub struct FireSpread {
    /// Pins'-clock seconds.
    pub at: f64,
    pub prefab: u32,
    pub pos: [f32; 3],
    #[serde(default)]
    pub rest_after: Option<f32>,
    #[serde(default)]
    pub rest: Option<[f32; 3]>,
    #[serde(default)]
    pub life: Option<f32>,
    #[serde(default)]
    pub think: Option<f64>,
    /// Vanilla's id (`fireball_unrest`).
    #[serde(default)]
    pub uid: Option<u64>,
    #[serde(default)]
    pub rest_at: Option<f64>,
}

/// Whether vanilla's resting fireball `uid` was nudged off rest at its `Think` at sim `t`.
/// Gotcha: `uid` is the fireball's carried vanilla id (`FireBall::uid`), never a `NetIndex` key: no `vanilla_rows` gate.
pub fn unrest(world: &World, uid: Option<u64>, t: f32) -> bool {
    let (Some(uid), Some(clock)) = (uid, clock(world)) else { return false };
    let Some(pins) = world.get_resource::<SpawnPins>() else { return false };
    let Some(ts) = pins.combat.fireball_unrest.get(&uid.to_string()) else { return false };
    let at = clock + f64::from(t - world.resource::<crate::sim::SimTime>().seconds());
    ts.iter().any(|&u| (u - at).abs() < 0.01)
}

/// port: FireBall.ServerInit of a fireball restored from the save (in `lifecycle::server_init`):
/// pinned, it lies where saved with its recorded timers; else it rolls them and settles.
#[crate::probe::hit]
pub fn server_init_loaded(world: &mut World, e: Entity) {
    if world.get::<FireBall>(e).is_some() {
        return;
    }
    let Some(rec) = world.get::<SavedRecord>(e) else { return };
    let flags = rec.0.base_entity.as_ref().map_or(0, |b| b.flags);
    let Some((uid, prefab)) = world.get::<Networkable>(e).map(|n| (n.id.0, n.prefab_id)) else { return };
    let Some(fields) = world.resource::<Prefabs>().get(prefab).and_then(|p| p.fields.fireball.clone()) else {
        return;
    };
    let pos: PVec3 = world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into());
    let pin = world
        .get_resource::<SpawnPins>()
        .and_then(|p| p.combat.saved_fireballs.iter().find(|s| s.uid == uid).copied());
    let fb = match pin {
        Some(s) => FireBall::on_clock(fields, pos, s.think, s.die, uid),
        None => rolled(world, e, fields),
    };
    world.entity_mut(e).insert((fb, EntityFlags(flags)));
    if pin.is_none() {
        crate::item_physics::launch(world, e, PVec3::ZERO);
    }
}

fn clock(world: &World) -> Option<f64> {
    crate::populate::pinned::clock(world)
}

/// Spawns each pinned spread child now due, with its recorded rest and lifetime.
pub fn spread_frame(world: &mut World) {
    let Some(now) = clock(world) else { return };
    loop {
        let Some(mut pins) = world.get_resource_mut::<SpawnPins>() else { return };
        let q = &mut pins.combat.fireball_spreads;
        let Some(s) = q.front().copied().filter(|s| s.at <= now) else { return };
        q.pop_front();
        let [x, y, z] = s.pos;
        let pin = FirePin { pos: s.pos, rest_after: s.rest_after, rest: s.rest, life: s.life, think: s.think, uid: s.uid, rest_at: s.rest_at };
        spawn_fireball(world, s.prefab, rsf_physics::v3(x, y, z), Some(pin));
    }
}

/// When the next pinned spread child is due, sim seconds.
pub fn spread_next_due(world: &World) -> Option<f32> {
    let now = clock(world)?;
    let at = world.get_resource::<SpawnPins>()?.combat.fireball_spreads.front()?.at;
    let s = world.resource::<crate::sim::SimTime>().seconds();
    let t = s + (at - now).max(0.0) as f32;
    // Gotcha: a gap under half an f32 ulp rounds to now, and the loop re-steps that instant forever.
    Some(if at > now && t <= s { s.next_up() } else { t })
}
