//! DigitalClock's host side: alarms (RPC_SetAlarms, Save/Load), the TOD `OnMinute` listener and
//! the ringing RPCs; power and ringing state are rsf-io's (`rsf_io::clock`).

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::{DigitalClock as ProtoClock, DigitalClockAlarm, DigitalClockMessage};

use crate::deployable::ctx::{ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::io::IoState;
use crate::persist::load::SavedRecord;

const TICKS_PER_DAY: i64 = 864_000_000_000;
const MAX_ALARMS: usize = 5;

/// `alarms` (TimeSpan hours, minutes, active) and `muted`.
#[derive(Component, Debug, Clone, Default)]
pub struct Clock {
    pub alarms: Vec<(i32, i32, bool)>,
    pub muted: bool,
}

/// port: DigitalClockEx.ToTimeSpan — whole minutes (Mathf.RoundToInt).
#[crate::probe::hit]
fn to_time_span(value: f32) -> (i32, i32) {
    let num = crate::math::mathf::round_to_int(value * 60.0);
    (num / 60, num % 60)
}

/// port: DigitalClockEx.ToFloat
#[crate::probe::hit]
fn to_float((h, m): (i32, i32)) -> f32 {
    h as f32 + m as f32 / 60.0
}

/// The clock's alarms: set by RPC, else as its save loaded them (`Load`, at most 5).
fn clock(world: &World, e: Entity) -> Clock {
    if let Some(c) = world.get::<Clock>(e) {
        return c.clone();
    }
    let Some(saved) = world.get::<SavedRecord>(e).and_then(|r| r.0.digital_clock.as_ref()) else { return Clock::default() };
    let alarms = saved.alarms.iter().take(MAX_ALARMS).map(|a| {
        let (h, m) = to_time_span(a.time);
        (h, m, a.active)
    });
    Clock { alarms: alarms.collect(), muted: saved.muted }
}

/// port: DigitalClock.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity) -> ProtoClock {
    let c = clock(world, e);
    let alarms = c.alarms.iter().map(|&(h, m, active)| DigitalClockAlarm { time: to_float((h, m)), active }).collect();
    ProtoClock { alarms, muted: c.muted }
}

crate::probe::inventory::submit! { crate::probe::Port("DigitalClock.RPC_SetAlarms") }

/// port: DigitalClock.RPC_SetAlarms
#[crate::probe::hit]
pub fn rpc_set_alarms(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let _p = crate::probe::call(world, "DigitalClock.RPC_SetAlarms", |w| crate::probe::Site { ent: crate::probe::ent(w, rpc.target), ..Default::default() });
    if !crate::privilege::lookup::can_build(world, rpc.player) {
        return Ok(());
    }
    let m: DigitalClockMessage = rpc.read().game_proto(Limits::rpc()).or_kick(rpc)?;
    if m.alarms.len() > MAX_ALARMS || m.alarms.iter().any(|a| a.time < 0.0 || a.time >= 24.0) {
        return Ok(());
    }
    let alarms = m.alarms.iter().map(|a| {
        let (h, m) = to_time_span(a.time);
        (h, m, a.active)
    });
    world.entity_mut(rpc.target).insert(Clock { alarms: alarms.collect(), muted: m.muted });
    if let Some(id) = crate::io::node_id(world, rpc.target) {
        crate::io::with_io(world, |io| rsf_io::base::mark_dirty(io, id));
    }
    crate::deployable::ctx::update(world, rpc.target);
    Ok(())
}

/// port: DigitalClock.OnMinute — port: DigitalClock.CheckAlarms; `events` OnMinute calls this
/// frame (TOD_Time.AddHours).
#[crate::probe::hit]
pub fn on_minute(world: &mut World, events: u32) {
    if events == 0 {
        return;
    }
    let clocks: Vec<(u64, Entity)> = match world.get_resource::<IoState>() {
        Some(s) => s.io.nodes.values().filter(|n| matches!(n.kind, Kind::Clock { .. })).filter_map(|n| Some((n.id, *s.ents.get(&n.id)?))).collect(),
        None => return,
    };
    for _ in 0..events {
        let Some(ticks) = world.get_resource::<crate::metabolism::tod::TodClock>().map(|c| c.cycle.ticks().rem_euclid(TICKS_PER_DAY)) else { return };
        let (hours, minutes) = ((ticks / 36_000_000_000) as i32, (ticks / 600_000_000 % 60) as i32);
        for &(id, e) in &clocks {
            if !world.resource::<IoState>().io.nodes.get(&id).is_some_and(|n| n.is_on()) {
                continue;
            }
            for &(h, m, active) in &clock(world, e).alarms {
                if active && h == hours && m == minutes {
                    ring(world, e, id);
                }
            }
        }
    }
}

/// port: DigitalClock.Ring — the RPC, then rsf-io's state, invoke and MarkDirty.
#[crate::probe::hit]
fn ring(world: &mut World, e: Entity, id: u64) {
    let name = world.resource::<crate::truth::StringPool>().get("RPC_StartRinging");
    crate::entity::rpc::rpc_to_group(world, e, name, Vec::new());
    crate::io::with_io(world, |io| rsf_io::clock::ring(io, id));
}

/// DigitalClock.StopRinging's `RPC_StopRinging`.
pub fn stop_ringing_rpc(world: &mut World, e: Entity) {
    let name = world.resource::<crate::truth::StringPool>().get("RPC_StopRinging");
    crate::entity::rpc::rpc_to_group(world, e, name, Vec::new());
}
