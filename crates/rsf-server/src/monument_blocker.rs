//! `MonumentBlocker`'s auto-saved sync var `HealthSync` (weaver id 0, f32): set from health at
//! `ServerInit`, so a fresh blocker queues its `PackedSyncVar` send, and from every health change; the decay once its
//! grace period is over. TODO(exact): ServerInit's `UpdateStage` and the `RebuildNavigation` of ServerInit and DestroyShared.

use std::ops::Range;

use bevy_ecs::prelude::*;

use crate::entity::{Networkable, sync_vars};
use crate::truth::Prefabs;

const HEALTH_SYNC: u8 = 0;

fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    (b.len() >= 4).then(|| std::iter::once(0..4).collect())
}

fn is_blocker(world: &World, e: Entity) -> bool {
    world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|i| i.is("MonumentBlocker"))
}

/// `HealthSync`'s value; `None` off a blocker or without its bytes.
pub fn health_sync(world: &World, e: Entity) -> Option<f32> {
    let b = sync_vars::bytes(world, e)?.get(0..4)?;
    Some(f32::from_le_bytes(b.try_into().ok()?))
}

/// `HealthSync`'s weaver setter from `old`: unchanged (`IsSyncVarEqual`) or the value and `QueueSyncVar`.
fn set_health_sync(world: &mut World, e: Entity, old: f32, v: f32) {
    let Some(mut rec) = world.get_mut::<crate::entity::saved::Restored>(e) else { return };
    let Some(base) = rec.0.base_entity.as_deref_mut() else { return };
    let b = base.sync_vars.get_or_insert_with(|| vec![0; 4]);
    if b.len() < 4 {
        b.resize(4, 0);
    }
    // float.Equals: NaN equals NaN
    if old == v || (old.is_nan() && v.is_nan()) {
        return;
    }
    b[0..4].copy_from_slice(&v.to_le_bytes());
    sync_vars::queue(world, e, HEALTH_SYNC, layout);
}

pub const DECAY_TICK: &str = "MonumentBlocker.DecayTick";

/// `gracePeriodTimer` and when `lastDecayTick` was reset, seconds; `pendingGatherDamage`.
#[derive(Debug, Clone, Copy, Default)]
pub struct DecayClock {
    grace: f32,
    last: f32,
    pending: f32,
}

/// `pendingGatherDamage += add`, and what it is now.
pub fn pending_gather(world: &mut World, e: Entity, add: f32) -> f32 {
    let c = clocks(world).entry(e).or_default();
    c.pending += add;
    c.pending
}

/// port: MonumentBlocker.DecayTick — past its grace a blocker is hit for `DecayPerMinuteTick`. A recorded world's
/// timer runs on vanilla's ticks (`clocks::queues`).
#[crate::probe::hit]
pub fn decay_tick(world: &mut World, e: Entity) {
    if crate::determinism::start::is_recorded(world) {
        return;
    }
    let field = |k: &str| crate::deployable::ctx::prefab(world, e)?.io.as_ref()?.get(k)?.as_f64().map(|v| v as f32);
    let (Some(minutes), Some(damage)) = (field("DecayGracePeriodMinutes"), field("DecayPerMinuteTick")) else { return };
    let now = crate::determinism::start::time(world);
    let Some(clock) = clocks(world).get_mut(&e) else { return };
    clock.grace += now - clock.last;
    clock.last = now;
    if clock.grace > minutes * 60.0 {
        let at = crate::entity::bounds::position(world, e).unwrap_or(rsf_physics::Vec3::ZERO);
        let decay = crate::truth::fields::damage_type("Decay").unwrap_or(19);
        let mut info = crate::combat::hit::HitInfo::new_damage(None, e, decay, damage, at, rsf_physics::Vec3::ZERO);
        crate::gather::resource::on_attacked(world, e, &mut info);
    }
}

fn clocks(world: &mut World) -> &mut rustc_hash::FxHashMap<Entity, DecayClock> {
    &mut world.resource_mut::<crate::entity::NetIndex>().into_inner().1.blockers
}

/// port: MonumentBlocker.Save — on disk, the grace timer.
#[crate::probe::hit]
pub fn save_disk(world: &World, e: Entity, msg: &mut rsf_proto::generated::protobuf::Entity) {
    if crate::determinism::start::is_recorded(world) {
        return;
    }
    if let Some(c) = world.get_resource::<crate::entity::NetIndex>().and_then(|n| n.1.blockers.get(&e)) {
        msg.monument_blocker = Some(Box::new(rsf_proto::generated::protobuf::MonumentBlocker { grace_period_timer: c.grace }));
    }
}

/// `ServerInit`'s decay: `lastDecayTick = 0`, `InvokeRepeating(DecayTick, 60, 60)` (a loaded blocker's comes from the
/// start list).
fn start_decay(world: &mut World, e: Entity) {
    let last = crate::determinism::start::time(world);
    let grace = world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.monument_blocker.as_deref()).map_or(0.0, |m| m.grace_period_timer);
    clocks(world).insert(e, DecayClock { grace, last, pending: 0.0 });
    crate::entity::invoke_handler::invoke_randomized(world, e, DECAY_TICK, 60.0, 60.0, 0.0);
}

/// How a dead resource goes: `MonumentBlocker.OnDied` kills with gibs.
pub fn kill_mode(world: &World, e: Entity) -> rsf_net::DestroyMode {
    if is_blocker(world, e) { rsf_net::DestroyMode::GIB } else { rsf_net::DestroyMode::NONE }
}

/// The blocker's side of `OnHealthChanged`: `HealthSync = health`.
pub fn sync_health(world: &mut World, e: Entity) {
    if is_blocker(world, e) {
        let health = world.get::<crate::gather::resource::Resource>(e).map_or(0.0, |r| r.health);
        crate::monument_blocker_port::set_health_sync(world, e, health);
    }
}

/// The blocker's side of `UpdateNetworkStage`: a new stage on a live blocker shows its gibs.
pub fn spawn_gib_stage(world: &mut World, e: Entity, old: i32, new: i32) {
    let health = world.get::<crate::gather::resource::Resource>(e).map_or(0.0, |r| r.health);
    if is_blocker(world, e)
        && let Some(stage) = crate::monument_blocker_port::update_network_stage_gib(old, new, health)
    {
        crate::deployable::ctx::rpc_group(world, e, "Client_SpawnGibStage", crate::deployable::ctx::Args::new().i32(stage));
    }
}

/// port: MonumentBlocker.ServerInit — `HealthSync = health`, then the decay.
#[crate::probe::hit(vector = server_init_vector)]
pub fn server_init(world: &mut World, e: Entity) {
    if is_blocker(world, e) {
        start_decay(world, e);
        let health = world.get::<crate::gather::resource::Resource>(e).map_or(0.0, |r| r.health);
        // gotcha: SaveRestore runs Spawn before Load, so even a loaded blocker's var is still the
        // fresh object's 0 here: every blocker queues its send
        set_health_sync(world, e, 0.0, health);
    }
}

/// [`server_init`] after its `base.ServerInit` on `this` (`ResourceEntity`'s full health): the
/// captures are fresh spawns over the bench's mid-ServerInit save.
fn server_init_vector(world: &mut World, v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
    use crate::vector::{Cx, FromProbe};
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    crate::gather::resource::server_init(world, e);
    server_init(world, e);
    Ok(None)
}

fn write_health_sync(w: &mut World, e: Entity, v: &crate::vector::Json) -> Result<(), String> {
    let x = <f32 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
    let mut rec = w.get_mut::<crate::entity::saved::Restored>(e).ok_or("no record")?;
    let base = rec.0.base_entity.as_deref_mut().ok_or("no baseEntity")?;
    let b = base.sync_vars.get_or_insert_with(|| vec![0; 4]);
    b.resize(b.len().max(4), 0);
    b[0..4].copy_from_slice(&x.to_le_bytes());
    Ok(())
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "__sync_HealthSync",
        read: |w, e| is_blocker(w, e).then(|| crate::probe::V::F32(health_sync(w, e).unwrap_or(0.0))),
        set: Some(write_health_sync),
    }
}
