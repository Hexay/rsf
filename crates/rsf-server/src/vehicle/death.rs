//! Pinned vehicle deaths (`rsf.pins` `vehicle_deaths`, tools/replay `vehicle_deaths.rs`): the
//! damage that killed them came from vanilla's rigidbody collisions, which the server does not
//! run; at the recorded time the vehicle dies (`OnDied`), a helicopter with its explosion and
//! fireballs.

use bevy_ecs::prelude::*;
use rsf_net::{DestroyMode, Effect};
use rsf_physics::Vec3 as PVec3;
use rsf_proto::generated::global::EffectData;
use serde::Deserialize;

use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex, Networkable, Transform, kill};
use crate::gather::pins::SpawnPins;
use crate::net::{Outbox, SendInfo, encode};
use crate::truth::{Prefabs, StringPool};

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct DeathPin {
    /// Pins'-clock seconds.
    pub t: f64,
    pub uid: u64,
    pub prefab: u32,
    pub pos: [f32; 3],
}

/// A fresh vehicle of ours (its uid is not vanilla's) within this of the recorded pose.
const MATCH: f32 = 5.0;
/// `BaseHelicopter.OnDied`'s fireballs land 0.5..4 m from the centre, minus 0.5.
const FIREBALL_REACH: f32 = 4.5;
const FIREBALL_SITE: &str = "BaseHelicopter.OnDied";

/// Per frame: the deaths now due.
pub fn frame(world: &mut World) {
    let Some(t) = crate::populate::pinned::clock(world) else { return };
    let due: Vec<DeathPin> = match world.get_resource_mut::<SpawnPins>() {
        Some(mut p) => {
            let q = &mut p.vehicles.vehicle_deaths;
            let n = q.iter().take_while(|d| d.t <= t).count();
            q.drain(..n).collect()
        }
        None => return,
    };
    for d in due {
        if world.get_resource::<Died>().is_some_and(|s| s.0.contains(&d.uid)) {
            continue;
        }
        if let Some(e) = find(world, &d) {
            on_died(world, e);
        }
    }
}

/// Net ids that died through [`on_died`]: a helicopter killed by its pinned impact damage
/// (`heli_damage`) skips its death pin (whose position fallback could take another).
#[derive(Resource, Debug, Default)]
pub struct Died(pub std::collections::HashSet<u64>);

fn find(world: &mut World, d: &DeathPin) -> Option<Entity> {
    let by_uid = world.resource::<NetIndex>().0.get(&NetId(d.uid)).copied();
    if let Some(e) = by_uid.filter(|&e| world.get::<Networkable>(e).is_some_and(|n| n.prefab_id == d.prefab)) {
        return Some(e);
    }
    let at = rsf_physics::v3(d.pos[0], d.pos[1], d.pos[2]);
    world
        .query::<(Entity, &Networkable, &Transform)>()
        .iter(world)
        .filter(|(_, n, _)| n.prefab_id == d.prefab)
        .map(|(e, _, tf)| (e, (PVec3::from(tf.position) - at).length()))
        .filter(|&(_, dist)| dist <= MATCH)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(e, _)| e)
}

/// port: BaseHelicopter.OnDied (explosion, server gibs (`create_gibs`), fireballs outside a safe zone) →
/// BaseCombatEntity.OnDied's `Kill(Gib)`; other vehicles only the latter. The seats' riders are
/// put off by the kill (`dismount::dismount_all_players`).
#[crate::probe::hit]
pub(crate) fn on_died(world: &mut World, e: Entity) {
    let Some(info) = super::prefab(world, e).cloned() else { return };
    if let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0) {
        world.get_resource_or_insert_with(Died::default).0.insert(id);
    }
    if info.is("BaseHelicopter") {
        let pos: PVec3 = world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into());
        if let Some(fx) = info.fields.vehicle.as_ref().and_then(|v| v.explosion_effect.clone()) {
            broadcast_effect(world, &fx, pos);
        }
        create_gibs(world, e);
        let safe = crate::world::safe_zone_trigger::in_safe_zone(world, e);
        let fireball = info.fields.vehicle.as_ref().and_then(|v| v.fireball.clone()).filter(|_| !safe);
        if let Some(id) = fireball.and_then(|f| world.resource::<Prefabs>().id_of(&f)) {
            let center = crate::entity::bounds::center_point(world, e);
            for _ in 0..12 {
                spawn_fireball(world, id, center);
            }
        }
    }
    kill::kill_mode(world, e, DestroyMode::GIB);
}

/// port: BaseHelicopter.OnDied's `ServerGib.CreateGibs(serverGibs, …, velocity × 0.25, 3)`. Pieces
/// are in truth for the CH47's gibs only (ch47.json); other prefabs' `serverGibs` make none here.
#[crate::probe::hit]
fn create_gibs(world: &mut World, e: Entity) {
    let path = crate::events::raw_field(world, e, "serverGibs").and_then(|v| v.as_str().map(str::to_lowercase));
    let Some(d) = world.get_resource::<crate::events::ch47::data::Ch47Data>() else { return };
    if path.is_none_or(|p| p != d.gib_prefab.to_lowercase()) || d.gibs.is_empty() {
        return;
    }
    let (gib_path, gibs) = (d.gib_prefab.clone(), d.gibs.clone());
    let (pos, rot, vel) = match world.get::<crate::events::ch47::Ch47>(e) {
        Some(c) => (c.pos, c.rot, c.vel),
        None => (
            world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into()),
            crate::entity::bounds::rotation_of(world, e),
            PVec3::ZERO,
        ),
    };
    crate::events::heli::wreck::create_gibs_from(world, &gib_path, &gibs, pos, rot, vel * 0.25);
}

/// `Effect.server.Run(…, broadcast: true)`: to every connection.
fn broadcast_effect(world: &mut World, path: &str, pos: PVec3) {
    let id = world.resource::<StringPool>().get(path);
    if id == 0 {
        return;
    }
    let v = |x: f32, y: f32, z: f32| rsf_proto::generated::unityengine::Vector3 { x, y, z };
    let fx = EffectData { pooledstringid: id, origin: v(pos.x, pos.y, pos.z), normal: v(0.0, 1.0, 0.0), ..Default::default() };
    let conns: Vec<_> = world.query::<&Player>().iter(world).filter_map(|p| p.owner).collect();
    if let Some(data) = encode(&Effect(fx)) {
        world.resource_mut::<Outbox>().broadcast(conns, &data, SendInfo::RELIABLE);
    }
}

/// One of the death's fireballs: the recorded one nearest the centre (its rest and lifetime),
/// else rolled — `onUnitSphere × Range(0.5, 4)` out (no raycast), pushed along it.
fn spawn_fireball(world: &mut World, prefab: u32, center: PVec3) {
    let near = world.get_resource_mut::<SpawnPins>().and_then(|mut p| {
        let list = p.fireballs.as_mut()?;
        let d = |q: &crate::gather::pins::FirePin| (rsf_physics::v3(q.pos[0], q.pos[1], q.pos[2]) - center).length();
        let i = (0..list.len()).filter(|&i| d(&list[i]) <= FIREBALL_REACH).min_by(|&a, &b| d(&list[a]).total_cmp(&d(&list[b])))?;
        Some(list.remove(i))
    });
    if let Some(pin) = near {
        let at = rsf_physics::v3(pin.pos[0], pin.pos[1], pin.pos[2]);
        crate::weapons::fireball::spawn_fireball(world, prefab, at, Some(pin));
        return;
    }
    let [x, y, z] = crate::rand::inside_unit_sphere(world, FIREBALL_SITE);
    let dir = rsf_physics::math::unity::normalized_managed(rsf_physics::v3(x, y, z));
    let reach = crate::rand::range(world, FIREBALL_SITE, 0.5, 4.0);
    let at = center + dir * reach - dir * 0.5;
    if let Some(f) = crate::weapons::fireball::spawn_fireball(world, prefab, at, None) {
        let speed = crate::rand::range(world, FIREBALL_SITE, 3.0, 10.0);
        crate::item_physics::launch(world, f, dir * speed);
    }
}
