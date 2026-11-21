//! `CargoPlane`: spawned by the airdrop event (a random drop position) or a supply signal
//! (`InitDropPosition` before `Spawn`), it flies from 2 world sizes out across the drop position
//! at `HighestPoint + 250`, spawns its `prefabDrop` at half way and dies at the far end. Vector
//! maths is Mono's (wide, narrowed per store: `math::unity`).

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};
use rsf_proto::generated::protobuf::{CargoPlane as ProtoPlane, Entity as ProtoEntity};
use rsf_proto::generated::unityengine::Vector3;

use crate::entity::bounds::StoredRotation;
use crate::entity::net_cached::with_query;
use crate::entity::{Networkable, Transform};
use crate::item_physics::net_position::{self, PositionTick};
use crate::math::{mathf, unity};
use crate::sim::SimTime;
use crate::world::height::{TERRAIN_HEIGHT, TERRAIN_Y};

const UPDATE_DROP: &str = "CargoPlane.UpdateDropPosition";
const RANDOM_DROP: &str = "CargoPlane.RandomDropPosition";

#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct CargoPlane {
    pub start_pos: PVec3,
    pub end_pos: PVec3,
    pub seconds_to_take: f32,
    pub seconds_taken: f32,
    pub dropped: bool,
    pub drop_position: PVec3,
}

/// `InitDropPosition`'s position, set before `Spawn` (`SupplySignal.Explode`).
#[derive(Component, Debug, Clone, Copy)]
pub struct InitDrop(pub PVec3);

/// port: CargoPlane.InitDropPosition — `y` zeroed.
#[crate::probe::hit]
pub fn init_drop_position(world: &mut World, e: Entity, p: PVec3) {
    world.entity_mut(e).insert(InitDrop(v3(p.x, 0.0, p.z)));
}

/// port: CargoPlane.ServerInit → Initialize — a random drop position unless one was set, then
/// the path. Starts the `syncPosition` tick. A disk record is `Load`ed first.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if world.get::<CargoPlane>(e).is_some() {
        return;
    }
    if let Some(m) = world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.cargo_plane.as_deref().cloned()) {
        load(world, e, &m);
    }
    initialize(world, e);
    // the prefab's `globalBroadcast`
    crate::entity::groups::set_global_broadcast(world, e);
    net_position::start_with(world, e, net_position::RATE, false);
}

/// port: CargoPlane.Load (fromDisk) — `UpdateDropPosition` keeps the loaded progress.
#[crate::probe::hit]
fn load(world: &mut World, e: Entity, m: &ProtoPlane) {
    let p = |v: &Vector3| v3(v.x, v.y, v.z);
    world.entity_mut(e).insert(CargoPlane {
        start_pos: p(&m.start_pos),
        end_pos: p(&m.end_pos),
        seconds_to_take: m.seconds_to_take,
        seconds_taken: m.seconds_taken,
        dropped: m.dropped,
        drop_position: p(&m.drop_position),
    });
}

/// `CargoPlane.Save` of a plane to disk; nothing for anything else.
pub fn save(world: &World, e: Entity, info: crate::entity::save::SaveInfo, msg: &mut ProtoEntity) {
    // a loaded record's disk-only message never reaches the network form
    if !info.for_disk {
        msg.cargo_plane = None;
    }
    if let Some(c) = world.get::<CargoPlane>(e).filter(|_| info.for_disk) {
        save_plane(c, msg);
    }
}

/// port: CargoPlane.Save — disk only.
#[crate::probe::hit]
fn save_plane(c: &CargoPlane, msg: &mut ProtoEntity) {
    let p = |v: PVec3| Vector3 { x: v.x, y: v.y, z: v.z };
    msg.cargo_plane = Some(Box::new(ProtoPlane {
        start_pos: p(c.start_pos),
        end_pos: p(c.end_pos),
        seconds_to_take: c.seconds_to_take,
        seconds_taken: c.seconds_taken,
        dropped: c.dropped,
        drop_position: p(c.drop_position),
    }));
}

/// port: CargoPlane.Initialize — `dropPosition` is `InitDrop`'s, else a loaded one's.
#[crate::probe::hit]
fn initialize(world: &mut World, e: Entity) {
    let loaded = world.get::<CargoPlane>(e).map(|c| c.drop_position);
    let drop_position = world.entity_mut(e).take::<InitDrop>().map(|d| d.0).or(loaded).unwrap_or(PVec3::ZERO);
    let drop = if drop_position == PVec3::ZERO { random_drop_position(world, e) } else { drop_position };
    update_drop_position(world, e, drop);
}

fn filter(world: &World, e: Entity) -> crate::spawn::filter::SpawnFilter {
    super::raw_field(world, e, "filter").and_then(|v| crate::truth::spawns::filter_from_json(&v).ok()).unwrap_or_default()
}

fn world_size(world: &World) -> f32 {
    world.resource::<crate::world::WorldInfo>().height.size()
}

/// port: CargoPlane.RandomDropPosition — up to 100 tries within a third of the world for a
/// point the filter accepts.
#[crate::probe::hit]
fn random_drop_position(world: &mut World, e: Entity) -> PVec3 {
    let f = filter(world, e);
    let x = world_size(world);
    let mut num = 100.0f32;
    loop {
        let [px, _, pz] = crate::rand::vector3_range(world, RANDOM_DROP, 0.0 - x / 3.0, x / 3.0);
        let factor = world.get_resource::<crate::world::layers::TerrainLayers>().map_or(1.0, |l| f.factor_world(l, px, pz));        if factor != 0.0 {
            return v3(px, 0.0, pz);
        }
        num -= 1.0;
        if num <= 0.0 {
            return v3(px, 0.0, pz);
        }
    }
}

/// port: CargoPlane.UpdateDropPosition — a random heading through the drop position, ±5 % speed.
#[crate::probe::hit]
fn update_drop_position(world: &mut World, e: Entity, drop: PVec3) {
    let x = world_size(world);
    let y = (TERRAIN_Y + TERRAIN_HEIGHT) + 250.0;
    let [sx, _, sz] = crate::rand::vector3_range(world, UPDATE_DROP, -1.0, 1.0);
    let mut start = unity::normalized_v(v3(sx, 0.0, sz));
    let d = x * 2.0;
    start = v3(start.x * d, start.y * d, start.z * d);
    start.y = y;
    let mut end = v3(-start.x, -start.y, -start.z);
    end.y = start.y;
    start = v3(start.x + drop.x, start.y + drop.y, start.z + drop.z);
    end = v3(end.x + drop.x, end.y + drop.y, end.z + drop.z);
    let mut seconds = unity::magnitude(v3(start.x - end.x, start.y - end.y, start.z - end.z)) / 50.0;
    seconds *= crate::rand::range(world, UPDATE_DROP, 0.95, 1.05);
    let q = unity::look_rotation(v3(end.x - start.x, end.y - start.y, end.z - start.z), v3(0.0, 1.0, 0.0));
    let stored = StoredRotation::new(q);
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = start.into();
        tf.rotation = stored.euler;
    }
    let (seconds_taken, dropped) = world.get::<CargoPlane>(e).map_or((0.0, false), |c| (c.seconds_taken, c.dropped));
    world.entity_mut(e).insert((
        stored,
        CargoPlane { start_pos: start, end_pos: end, seconds_to_take: seconds, seconds_taken, dropped, drop_position: drop },
    ));
    crate::plugins::event_hooks::airdrop(world, e, [drop.x, drop.y, drop.z]);
}

/// `Vector3.Lerp` (t clamped; wide per component).
fn lerp(a: PVec3, b: PVec3, t: f32) -> PVec3 {
    v3(mathf::lerp_exact(a.x, b.x, t), mathf::lerp_exact(a.y, b.y, t), mathf::lerp_exact(a.z, b.z, t))
}

/// Every plane's `Update` but one spawned this frame (its first is the next frame's), in net id order.
pub fn update(world: &mut World) {
    let (frame, dt) = {
        let t = world.resource::<SimTime>();
        (t.frame, t.delta)
    };
    let mut planes: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable, &CargoPlane), (), _>(world, |q, world| {
        q.iter(world).filter(|(_, n, _)| n.creation_frame != frame).map(|(e, n, _)| (n.id.0, e)).collect()
    });
    planes.sort_unstable_by_key(|p| p.0);
    for (_, e) in planes {
        tick(world, e, dt);
    }
}

/// port: CargoPlane.Update
#[crate::probe::hit]
fn tick(world: &mut World, e: Entity, dt: f32) {
    let Some(mut p) = world.get::<CargoPlane>(e).copied() else { return };
    p.seconds_taken += dt;
    let num = mathf::inverse_lerp_exact(0.0, p.seconds_to_take, p.seconds_taken);
    if !p.dropped && num >= 0.5 {
        p.dropped = true;
        let at = world.get::<Transform>(e).map_or(crate::math::Vec3::new(0.0, 0.0, 0.0), |t| t.position);
        if let Some(path) = super::raw_field(world, e, "prefabDrop").and_then(|v| v.as_str().map(str::to_owned))
            && let Some(drop) = super::spawn_with(world, &path, at, super::supply_drop::global_broadcast)
        {
            crate::plugins::event_hooks::pair(world, rsf_plugins::Hook::OnSupplyDropDropped, drop, e);
        }
    }
    let pos = lerp(p.start_pos, p.end_pos, num);
    if let Some(mut tf) = world.get_mut::<Transform>(e) {
        tf.position = pos.into();
    }
    if let Some(mut t) = world.get_mut::<PositionTick>(e) {
        t.changed = true;
    }
    world.entity_mut(e).insert(p);
    if num >= 1.0 {
        crate::entity::kill::kill(world, e);
    }
}
