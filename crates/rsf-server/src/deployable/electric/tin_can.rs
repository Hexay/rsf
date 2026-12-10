//! TinCanAlarm's wire: its state lives in the `Restored` record's `tinCanAlarm` (`with_tin_can`,
//! the racks pattern), so Save writes it. The trip trigger volume (`OnObjectAdded`,
//! `small::entities_port::tin_can_on_object_added`) is not wired yet.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, TinCanAlarm as ProtoTinCan};

use crate::combat::damage;
use crate::combat::hit::HitInfo;
use crate::deployable::ctx::{self, Args};
use crate::entity::saved::Restored;

const TIN_CAN: &str = "TinCanAlarm";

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
fn trigger_alarm(world: &mut World, e: Entity) {
    ctx::rpc_group(world, e, "RPC_TriggerAlarm", Args::new());
}

/// The can's `wireGroundWatch`: its second GroundWatch (placement order).
const WIRE_WATCH: usize = 1;

/// port: TinCanAlarm.CutWire — unarmed, `UpdateWireTip` deactivates the wire tip and its watch.
/// TODO(exact): UpdateTrigger (the trip volume is not wired).
#[crate::probe::hit]
fn cut_wire(world: &mut World, e: Entity) {
    trigger_alarm(world, e);
    with_tin_can(world, e, |t| t.end_point = Default::default());
    crate::building::ground_watch::set_watch_active(world, e, WIRE_WATCH, false);
    ctx::update(world, e);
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
