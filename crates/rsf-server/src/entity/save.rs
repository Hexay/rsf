//! Network snapshots: the `Save(SaveInfo)` chain for a viewer, and `SendAsSnapshot`.
//! Field choices are checked against a vanilla owner snapshot in docs/server/SERVER.md.

use bevy_ecs::prelude::*;
use rsf_net::CachedEntities;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{BaseEntity, BaseNetworkable, Entity as ProtoEntity};

use super::groups::Subscriber;
use super::held::{Held, save_held};
use super::player::Player;
use super::saved::{LimitNetworking, Restored};
use super::{Networkable, Transform};
use crate::net::{ConnId, Outbox, SendInfo};
use crate::sim::SimTime;

/// The part of `SaveInfo` the server needs: who receives it, the snapshot time and frame, and
/// `forDisk` (the `.sav` form, `persist`; `for_connection` is then [`SaveInfo::NO_CONNECTION`]).
#[derive(Debug, Clone, Copy)]
pub struct SaveInfo {
    pub for_connection: ConnId,
    pub time: f32,
    pub frame: u64,
    pub for_disk: bool,
    /// `cachedTime.RealTimeSinceStartup` as recorded; None: ours' clock ([`Self::real_time`]).
    pub real: Option<f32>,
}

impl SaveInfo {
    /// `forConnection == null`: matches no connection.
    pub const NO_CONNECTION: ConnId = ConnId(u64::MAX);

    /// `GetSaveCache`'s `SaveInfo { forDisk = true }`.
    pub fn disk(time: f32, frame: u64) -> Self {
        Self {
            for_connection: Self::NO_CONNECTION,
            time,
            frame,
            for_disk: true,
            real: None,
        }
    }

    /// `cachedTime.Time`: vanilla's `Time.time` at the save. `time` is `SimTime`'s, which lockstep
    /// counts from boot, not from its start frame (`determinism::start::time`).
    pub fn game_time(self, world: &World) -> f32 {
        let Some(s) = world.get_resource::<crate::determinism::start::StartFrame>() else { return self.time };
        if self.frame == world.resource::<SimTime>().frame {
            return crate::determinism::start::time(world);
        }
        (self.frame.saturating_sub(s.frame) as f64 * s.dt) as f32
    }

    /// `cachedTime.RealTimeSinceStartup`, as [`Self::game_time`].
    pub fn real_time(self, world: &World) -> f32 {
        self.real.unwrap_or_else(|| crate::sim::real_time(world, self.game_time(world)))
    }
}

/// The whole `Save` chain for one networkable as `info.for_connection` sees it, or its disk form
/// (`persist::disk` brackets the parts; a part with disk-only fields branches on `for_disk`).
pub fn save(world: &World, e: Entity, info: SaveInfo) -> Option<ProtoEntity> {
    let net = world.get::<Networkable>(e)?;
    // the `Save` parts' vanilla `this` (`#[hit(host = true)]`)
    let _host = crate::probe::host_scope(Some(net.id.0));
    let mut msg = world
        .get::<Restored>(e)
        .map(|r| r.0.clone())
        .unwrap_or_default();
    if info.for_disk {
        crate::persist::disk::begin(world, e, &mut msg);
    } else {
        super::save_secrets::clear(world, e, info, &mut msg);
    }
    save_base_networkable(net, info, &mut msg);
    let (time, real) = (info.game_time(world), info.real_time(world));
    let engine = match world.get::<PinnedEngineTime>(e) {
        Some(p) => p.0,
        None if msg.environment.is_some() => engine_time(world, time, real),
        None => real,
    };
    let fixed = crate::persist::clocks::fixed_time(world, time);
    stamp_times(&mut msg, time, fixed, engine);
    if let Some(env) = msg.environment.as_mut()
        && let Some(dt) = crate::metabolism::tod::save_binary(world, info.time)
    {
        env.date_time = dt;
    }
    if let Some(tf) = world.get::<Transform>(e) {
        let scale = (!info.for_disk && world.get::<super::bounds::NetworkEntityScale>(e).is_some()).then(|| super::bounds::scale_of(world, e));
        let vehicle = world.resource::<crate::truth::Prefabs>().get(net.prefab_id).is_some_and(|p| p.is("BaseVehicle"));
        save_base_entity(tf, scale, info, if vehicle { fixed } else { time }, &mut msg);
        if !super::class_saves::nests_base(world, e) {
            super::sync_vars::auto_save(info, &mut msg);
        }
    }
    if let Some(h) = world.get::<Held>(e) {
        save_held(world, e, h, &mut msg);
        super::held::save_map(world, e, &mut msg);
        crate::building::wallpaper::place::save(world, e, &mut msg);
        crate::guns::magazine::save(world, e, info, &mut msg);
    }
    super::world_item::save_world_item(world, e, info, &mut msg);
    crate::weapons::save(world, e, info, &mut msg);
    crate::liquid::weapon::save(world, e, &mut msg);
    if super::save_chain::flat(world, e, "StabilityEntity") {
        crate::stability::save(world, e, info, &mut msg);
    }
    crate::building::save(world, e, &mut msg);
    crate::building::block_port::save_boat_block(world, e, info.for_disk, &mut msg);
    crate::combat::corpse::save(world, e, &mut msg);
    if crate::deployable::ctx::is(world, e, "ConstructableEntity") {
        crate::combat::repair_construct::save(world, e, info, &mut msg);
    }
    crate::combat::drop_container::save(world, e, &mut msg);
    crate::privilege::save(world, e, info, &mut msg);
    crate::base::save(world, e, info, &mut msg);
    crate::deployable::save(world, e, info, &mut msg);
    super::class_saves::save(world, e, info, &mut msg);
    if crate::deployable::ctx::is(world, e, "ContainerIOEntity") {
        if super::save_chain::flat(world, e, "ContainerIOEntity") {
            crate::persist::disk::container_io_save(world, e, info, &mut msg);
        }
    } else if super::save_chain::flat(world, e, "IOEntity") {
        crate::io::save::save(world, e, info, &mut msg);
    }
    if crate::deployable::ctx::is(world, e, "PowergridFuseBox") {
        crate::persist::disk::fuse_box_save(world, e, &mut msg);
    }
    crate::loot::hackable::save(world, e, info, &mut msg);
    crate::npc::save(world, e, info, &mut msg);
    crate::npc::networking::save(world, e, info, &mut msg);
    crate::animal::critter_save(world, e, &mut msg);
    crate::livestock::record::save(info, &mut msg);
    crate::events::heli::save(world, e, &mut msg);
    crate::item_physics::gib::save(world, e, &mut msg);
    if !info.for_disk {
        crate::events::bradley::save(world, e, &mut msg);
    }
    crate::events::cargo::save(world, e, info, &mut msg);
    crate::events::cargo_plane::save(world, e, info, &mut msg);
    crate::events::cargo::crane::save(world, e, info, &mut msg);
    crate::events::hunt::save(world, e, &mut msg);
    crate::events::excavator_signal::save(world, e, &mut msg);
    if let Some(p) = world.get::<Player>(e) {
        super::save_player::save_player(world, e, p, info, &mut msg);
    }
    crate::vehicle::save(world, e, info, &mut msg);
    crate::vehicle::balloon_ground::save_velocity(world, e, &mut msg);
    crate::clocks::save(world, e, &mut msg);
    if info.for_disk {
        crate::persist::disk::finish(world, e, info, &mut msg);
    }
    crate::deployable::display::vending_invisible::save(world, e, info, &mut msg);
    crate::vehicle::engine::boat::save_balloon(world, e, time, &mut msg);
    crate::vehicle::shore_drift::save(world, e, time, &mut msg);
    crate::vehicle::player_boat::save(world, e, info.for_disk, time, &mut msg);
    Some(msg)
}

/// The per-send clocks of restored entities: `harborCrane.time = GetNetworkTime`
/// (HarborCraneContainerPickup.Save) and `environment.engineTime = RealTimeSinceStartup`
/// (EnvSync.Save; ours is `sim::real_time`, or [`PinnedEngineTime`]); `dateTime`:
/// `metabolism::tod`.
fn stamp_times(msg: &mut ProtoEntity, time: f32, fixed: f32, engine_time: f32) {
    // Only HarborCraneContainerPickup writes it: the other cranes' records load without one.
    if let Some(h) = msg.harbor_crane.as_mut().filter(|h| h.time != 0.0) {
        h.time = time;
    }
    if let Some(env) = msg.environment.as_mut() {
        env.engine_time = engine_time;
    }
    // Ragdoll.SaveComponent (a temp ragdoll's): `ragdoll.time = GetNetworkTime`.
    if let (Some(r), true) = (msg.ragdoll.as_mut(), msg.temporary_ragdoll.is_some()) {
        r.time = time;
    }
    // MagnetCrane.Save / TrainCar.Save (disk saves too): `GetNetworkTime`, BaseVehicle's `FixedTime`.
    if let Some(c) = msg.crane.as_mut() {
        c.time = fixed;
    }
    if let Some(t) = msg.base_train.as_mut() {
        t.time = fixed;
    }
}

/// EnvSync.Save's `engineTime`, a wall clock (`cachedTime.RealTimeSinceStartup`): vanilla's for
/// its snapshot at the same `time` (`clock_ticks.engine_times`; the read's place in the frame),
/// else `real` when `clock_ticks.rt_steps` follow vanilla's frames, else `time` plus the skew of the
/// latest snapshot before (a frameless tap's only view of its stalls), else `real`.
fn engine_time(world: &World, time: f32, real: f32) -> f32 {
    let Some(pins) = world.get_resource::<crate::gather::pins::SpawnPins>() else { return real };
    let mut before: Option<(f32, f32)> = None;
    for &(t, v) in &pins.clocks.engine_times {
        if t == time.to_bits() {
            return f32::from_bits(v);
        }
        let (t, v) = (f32::from_bits(t), f32::from_bits(v));
        if t < time && before.is_none_or(|(b, _)| t > b) {
            before = Some((t, v));
        }
    }
    if !pins.clocks.rt_steps.is_empty() {
        return real;
    }
    before.map_or(real, |(t, v)| time + (v - t))
}

/// The fidelity director's fixed `environment.engineTime` (the client's cloud-scroll clock).
#[derive(Component, Debug, Clone, Copy)]
pub struct PinnedEngineTime(pub f32);

/// port: BaseNetworkable.Save
#[crate::probe::hit(host = true)]
fn save_base_networkable(net: &Networkable, info: SaveInfo, msg: &mut ProtoEntity) {
    msg.base_networkable = Some(Box::new(BaseNetworkable {
        uid: NetworkableId(net.id.0),
        group: net.group.unwrap_or(0),
        prefab_id: net.prefab_id,
    }));
    msg.created_this_frame = !info.for_disk && net.creation_frame == info.frame;
}

/// port: BaseEntity.Save — the pose over what the entity carries; `time` (`GetNetworkTime`, BaseVehicle's `FixedTime`; and `scale`, cleared
/// by `persist::disk::begin`) are network-only; `scale` = `localScale` when `networkEntityScale`.
#[crate::probe::hit(host = true)]
fn save_base_entity(tf: &Transform, scale: Option<rsf_physics::Vec3>, info: SaveInfo, time: f32, msg: &mut ProtoEntity) {
    let b = msg
        .base_entity
        .get_or_insert_with(|| Box::new(BaseEntity::default()));
    b.pos = tf.position.proto();
    b.rot = tf.rotation.proto();
    b.time = if info.for_disk { 0.0 } else { time };
    if let Some(s) = scale {
        b.scale = crate::math::Vec3::new(s.x, s.y, s.z).proto();
    }
}

/// `should_network_to_native`, answered first by a plugin's CanNetworkTo.
pub fn should_network_to(world: &mut World, target: Entity, viewer: Entity) -> bool {
    crate::plugins::net_hooks::can_network_to(world, target, viewer).unwrap_or_else(|| should_network_to_native(world, target, viewer))
}

/// port: BaseEntity.ShouldNetworkTo — a `limitNetworking` entity reaches only its parent player;
/// one that inherits its parent's network group asks the parent; players go through server occlusion.
#[crate::probe::hit]
pub fn should_network_to_native(world: &World, target: Entity, viewer: Entity) -> bool {
    if world.get::<LimitNetworking>(target).is_none() {
        return match super::held_children::network_parent(world, target) {
            Some(parent) => should_network_to_native(world, parent, viewer),
            None => crate::occlusion::network_to(world, target, viewer),
        };
    }
    // BaseEntity.ShouldNetworkTo's first check: a player limited by a plugin (Vanish) still sees itself.
    if target == viewer {
        return true;
    }
    if let Some(seen) = crate::deployable::market::drone_net::marker_reaches(world, target, viewer) {
        return seen;
    }
    let parent = world
        .get::<Held>(target)
        .and_then(|h| h.owner.map(|o| o.0))
        .or_else(|| {
            world
                .get::<Restored>(target)
                .and_then(|r| r.0.parent.as_deref().map(|p| p.uid.0))
        });
    let viewer_id = world.get::<Networkable>(viewer).map(|n| n.id.0);
    parent.is_some() && parent == viewer_id
}

/// `send_as_snapshot`, ordered.
pub fn send_snapshot(world: &mut World, viewer: Entity, target: Entity) {
    send_as_snapshot(world, viewer, target, true);
}

/// port: BaseNetworkable.SendAsSnapshot(Connection,bool) — `Entities` with the viewer's next
/// ordered counter, or `num` 0xffffffff unordered; a cacheable serialization (`ToStreamForNetwork`)
/// leaves the entity's network cache valid (`net_cache`).
/// Our callers' `ShouldNetworkTo` guard comes first (SendAsSnapshot itself has none).
#[crate::probe::hit]
pub fn send_as_snapshot(world: &mut World, viewer: Entity, target: Entity, ordered: bool) {
    if should_network_to(world, target, viewer) {
        send_asked_snapshot(world, viewer, target, ordered);
    }
}

/// `send_as_snapshot` for a pair that was asked `should_network_to` this step (SendEntityUpdates).
pub fn send_asked_snapshot(world: &mut World, viewer: Entity, target: Entity, ordered: bool) {
    let clock = *world.resource::<SimTime>();
    let Some(conn) = world.get::<Subscriber>(viewer).map(|s| s.conn) else {
        return;
    };
    if super::warm_cache::pending(world, target) {
        super::warm_cache::install_one(world, target);
        super::warm_cache::consume(world, target);
    }
    if world.get::<super::net_cache::NetCache>(target).is_some() && super::net_cache::live(world, target).is_none() {
        super::net_cache::invalidate(world, target);
    }
    let info = SaveInfo { for_connection: conn, time: clock.seconds(), frame: clock.frame, for_disk: false, real: None };
    let mut stream = super::stream::Written::default();
    super::stream::to_stream_for_network(world, target, &mut stream, info);
    if stream.0.is_empty() {
        return;
    }
    let entity: std::sync::Arc<[u8]> = stream.0.into();
    let Some(mut sub) = world.get_mut::<Subscriber>(viewer) else {
        return;
    };
    let num = if ordered {
        sub.entity_updates = sub.entity_updates.wrapping_add(1);
        sub.entity_updates
    } else {
        rsf_net::UNORDERED
    };
    let msg = CachedEntities { num, entity };
    world
        .resource_mut::<Outbox>()
        .send_payload(conn, &msg, SendInfo::RELIABLE);
}
