//! TinCanAlarm's wire: its state lives in the `Restored` record's `tinCanAlarm` (`with_tin_can`,
//! the racks pattern), so Save writes it. What trips it: `tin_can_trigger`.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, Volume, v3};
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, TinCanAlarm as ProtoTinCan};

use crate::combat::damage;
use crate::combat::hit::HitInfo;
use crate::deployable::ctx::{self, Args, ReadOr, Rpc};
use crate::entity::Networkable;
use crate::entity::rpc_server::RpcError;
use crate::entity::saved::Restored;
use crate::math::unity::{distance_v, normalized_v};
use crate::physics::Physics;

pub(super) const TIN_CAN: &str = "TinCanAlarm";
/// `RPC_SetEndPoint`'s reach from the eyes.
const ARM_REACH: f32 = 3.0;
const MAX_WIRE_LENGTH: f64 = 6.0;
/// `IsGoingThroughWalls`' and `IsOnValidEntities`' layers.
const WALL_MASK: i32 = 1_218_519_297;
const END_MASK: i32 = 1_084_293_377;

pub fn is_tin_can(world: &World, e: Entity) -> bool {
    ctx::is(world, e, TIN_CAN)
}

/// The can's `tinCanAlarm` record (created on first use), `f`'s result.
fn with_tin_can<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut ProtoTinCan) -> R) -> Option<R> {
    let mut rec = world.get_mut::<Restored>(e)?;
    Some(f(rec.0.tin_can_alarm.get_or_insert_with(Default::default)))
}

/// port: TinCanAlarm.Save — `endPoint` and `loadedAmmoItemDefId` from the record.
/// TODO(exact): vanilla writes the loaded ammo from `loadedAmmoItem`, which Load leaves null.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if is_tin_can(world, e) {
        msg.tin_can_alarm.get_or_insert_with(Default::default);
    }
}

/// port: TinCanAlarm.TriggerAlarm
/// TODO(exact): ThrowLoadedItem (`loadedAmmoItem` is set only by an in-window item add).
#[crate::probe::hit]
pub(super) fn trigger_alarm(world: &mut World, e: Entity) {
    ctx::rpc_group(world, e, "RPC_TriggerAlarm", Args::new());
}

/// The can's `wireGroundWatch`: its second GroundWatch (placement order).
const WIRE_WATCH: usize = 1;

/// port: TinCanAlarm.CutWire — unarmed, `UpdateWireTip` deactivates the wire tip and its watch;
/// the zeroed record turns the trigger off (`tin_can_trigger`).
#[crate::probe::hit]
fn cut_wire(world: &mut World, e: Entity) {
    trigger_alarm(world, e);
    with_tin_can(world, e, |t| t.end_point = Default::default());
    crate::building::ground_watch::set_watch_active(world, e, WIRE_WATCH, false);
    ctx::update(world, e);
}

/// port: TinCanAlarm.OnDeployed
#[crate::probe::hit]
pub fn on_deployed(world: &mut World, e: Entity, player: Entity) {
    if is_tin_can(world, e) {
        super::rf::player_starts_arming(world, e, player);
    }
}

/// port: TinCanAlarm.RPC_SetEndPoint — not only the arming player's; the setter stops arming.
#[crate::probe::hit]
pub fn set_end_point(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let (e, player) = (rpc.target, rpc.player);
    let v = rpc.read().vector3().or_kick(rpc)?;
    let at = v3(v.x, v.y, v.z);
    let Some(origin) = super::tin_can_trigger::wire_origin(world, e) else { return Ok(()) };
    let max = ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get("maxWireLength")?.as_f64()).unwrap_or(MAX_WIRE_LENGTH) as f32;
    let refused = distance_v(crate::entity::bounds::eyes_position(world, player), at) > ARM_REACH
        || distance_v(origin, at) > max
        || !crate::entity::guards::is_visible_and_can_see(world, player, at)
        || through_walls(world, e, origin, at)
        || !in_valid_volume(world, at)
        || !on_valid_entities(world, at)
        || !super::can_build(world, player);
    if refused {
        return Ok(());
    }
    with_tin_can(world, e, |t| t.end_point = v);
    crate::building::ground_watch::set_watch_active(world, e, WIRE_WATCH, true);
    ctx::update(world, e);
    super::rf::player_stops_arming(world, e, player);
    Ok(())
}

/// port: TinCanAlarm.IsGoingThroughWalls
#[crate::probe::hit]
fn through_walls(world: &World, e: Entity, origin: Vec3, at: Vec3) -> bool {
    let (Some(phys), Some(id)) = (world.get_resource::<Physics>(), world.get::<Networkable>(e).map(|n| n.id.0)) else { return false };
    let hit = |from: Vec3, to: Vec3| phys.game().trace(from, normalized_v(to - from), 0.0, distance_v(origin, at), WALL_MASK, Some(id)).is_some();
    hit(origin, at) || hit(at, origin)
}

/// port: TinCanAlarm.IsInValidVolume — a Prevent_Building collider outside a monument refuses.
/// TODO(exact): `BlockPlacement` tags and `ColliderInfo.Flags.Tunnels` are not baked.
#[crate::probe::hit]
fn in_valid_volume(world: &World, at: Vec3) -> bool {
    let sphere = Volume::Sphere { center: at, radius: 0.1 };
    let map_free = world.get_resource::<Physics>().is_none_or(|p| p.world.prevent_building(&sphere).iter().all(|t| !t.monument.is_empty()));
    map_free && crate::building::entity_prevent::overlapping(world, &sphere).is_empty()
}

/// port: TinCanAlarm.IsOnValidEntities
#[crate::probe::hit]
fn on_valid_entities(world: &World, at: Vec3) -> bool {
    let near = crate::weapons::explosive::radius::vis_entities(world, at, 0.1, END_MASK);
    !near.into_iter().any(|e| ["AnimatedBuildingBlock", "ElevatorLift", "Elevator"].iter().any(|c| ctx::is(world, e, c)))
}

/// port: TinCanAlarm.OnGroundMissing — `main`/`wire`: `groundWatch`/`wireGroundWatch.OnGround()`.
/// A never-tipped can's wire watch is active (prefab default): clocks5-hunt-s1-tt can 25058.
/// TODO(exact): RPC_SetEndPoint re-arms it at `endPoint`; ours checks it at the can.
#[crate::probe::hit]
pub fn on_ground_missing(world: &mut World, e: Entity, main: bool, wire: bool) {
    if !main {
        crate::entity::kill::kill_mode(world, e, rsf_net::DestroyMode::GIB);
    } else if !wire {
        cut_wire(world, e);
    }
}

/// port: TinCanAlarm.OnAttacked — after `base.OnAttacked`, any non-heat damage trips it.
#[crate::probe::hit]
pub fn on_attacked(world: &mut World, e: Entity, info: &HitInfo) {
    if world.get_entity(e).is_ok()
        && is_tin_can(world, e)
        && crate::combat::hit_info_port::has_damage(info)
        && !info.damage_types.has(damage::HEAT)
    {
        trigger_alarm(world, e);
    }
}
