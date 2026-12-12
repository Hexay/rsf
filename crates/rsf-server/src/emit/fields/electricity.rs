//! The `electricity` group's hand field entries: out/emit/fields/electricity/ (research/emit/FIELDS.md).
//! IO state is rsf-io's graph node (`IoState`), keyed by the entity's net id; each read is None off its class.
// `/// field:` markers sit on macro invocations (FIELDS.md format); setters store as `Some(x.f = v)`
#![allow(unused_doc_comments, clippy::unit_arg)]

use bevy_ecs::prelude::{Entity, World};
use rsf_io::graph::Node;
use rsf_io::kind::Kind;
use serde_json::Value;

use crate::autoturret::Brain;
use crate::deployable::ctx;
use crate::entity::sync_vars;
use crate::io::IoState;
use crate::probe::{V, inventory};
use crate::spawn_group::puzzle_io::{last_reset, set_last_reset};
use crate::vector::FromValue;
use crate::vector::fields::UNMODELLED;
use crate::watch::{Field, Static};

/// Gotcha: the graph also holds non-IOEntity hosts (a BoxStorage an adaptor sits on).
fn node(w: &World, e: Entity) -> Option<&Node> {
    ctx::is(w, e, "IOEntity").then_some(())?;
    w.get_resource::<IoState>()?.io.nodes.get(&crate::io::node_id(w, e)?)
}

/// Gotcha: a state ours doesn't hold (no node, another class) must answer exactly `UNMODELLED`, which the
/// vector scope tolerates as it does an unregistered path; any other error skips the vector.
fn edit(w: &mut World, e: Entity, f: impl FnOnce(&mut Node) -> Option<()>) -> Result<(), String> {
    let id = crate::io::node_id(w, e).filter(|_| ctx::is(w, e, "IOEntity")).ok_or(UNMODELLED)?;
    let n = w.resource_mut::<IoState>().into_inner().io.nodes.get_mut(&id).ok_or(UNMODELLED)?;
    f(n).ok_or_else(|| UNMODELLED.to_string())
}

/// `changedCount`/`lastChangeTime`: the graph node's, else a nodeless turret's (`NPCAutoTurret`).
fn change<T>(w: &World, e: Entity, n: fn(&Node) -> T, b: fn(&Brain) -> T) -> Option<T> {
    node(w, e).map(n).or_else(|| w.get::<Brain>(e).filter(|_| ctx::is(w, e, "IOEntity")).map(b))
}

fn set_change(w: &mut World, e: Entity, n: impl FnOnce(&mut Node), b: impl FnOnce(&mut Brain)) -> Result<(), String> {
    if node(w, e).is_some() {
        return edit(w, e, |x| Some(n(x)));
    }
    ctx::is(w, e, "IOEntity").then_some(()).ok_or(UNMODELLED)?;
    b(&mut *w.get_mut::<Brain>(e).ok_or(UNMODELLED)?);
    Ok(())
}

fn kind<T>(w: &World, e: Entity, f: impl FnOnce(&Kind) -> Option<T>) -> Option<T> {
    f(&node(w, e)?.kind)
}

fn kind_mut(w: &mut World, e: Entity, f: impl FnOnce(&mut Kind) -> Option<()>) -> Result<(), String> {
    edit(w, e, |n| f(&mut n.kind))
}

fn arg<T: FromValue>(v: &Value) -> Result<T, String> {
    T::from_value(v).ok_or_else(|| format!("can't decode {v}"))
}

fn ent(id: Option<u64>) -> V {
    id.map_or(V::Null, V::Id)
}

fn ent_arg(v: &Value) -> Result<Option<u64>, String> {
    if v.is_null() { Ok(None) } else { arg(v).map(Some) }
}

fn v3_arg(v: &Value) -> Result<[f32; 3], String> {
    let p: rsf_physics::Vec3 = arg(v)?;
    Ok([p.x, p.y, p.z])
}

/// A class's auto-saved sync var bytes at `at` (its `__sync_` backing field).
fn sync<const N: usize>(w: &World, e: Entity, class: &str, at: usize) -> Option<[u8; N]> {
    ctx::is(w, e, class).then_some(())?;
    sync_vars::bytes(w, e)?.get(at..at + N)?.try_into().ok()
}

fn set_sync<const N: usize>(w: &mut World, e: Entity, class: &str, at: usize, b: [u8; N]) -> Result<(), String> {
    ctx::is(w, e, class).then_some(()).ok_or(UNMODELLED)?;
    let v = sync_vars::bytes_mut(w, e).ok_or(UNMODELLED)?;
    v.get_mut(at..at + N).ok_or(UNMODELLED)?.copy_from_slice(&b);
    Ok(())
}

fn restrictor_gear(k: &mut Kind) -> Option<&mut rsf_io::gearbox::GearBox> {
    match k {
        Kind::FlowRestrictor { gear: Some(g), .. } => Some(g),
        _ => None,
    }
}

/// field: IOEntity.currentEnergy
inventory::submit! { Field { path: "currentEnergy", read: |w, e| node(w, e).map(|n| V::Int(n.current_energy.into())),
    set: Some(|w, e, v| { let x = arg(v)?; edit(w, e, |n| Some(n.current_energy = x)) }) } }
/// field: IOEntity.cachedOutputsUsed
inventory::submit! { Field { path: "cachedOutputsUsed", read: |w, e| node(w, e).map(|n| V::Int(n.cached_outputs_used.into())),
    set: Some(|w, e, v| { let x = arg(v)?; edit(w, e, |n| Some(n.cached_outputs_used = x)) }) } }
/// field: IOEntity.changedCount
inventory::submit! { Field { path: "changedCount", read: |w, e| change(w, e, |n| n.changed_count, |b| b.io_changed_count).map(|x| V::Int(x.into())),
    set: Some(|w, e, v| { let x: i32 = arg(v)?; set_change(w, e, |n| n.changed_count = x, |b| b.io_changed_count = x) }) } }
/// field: IOEntity.lastChangeTime
inventory::submit! { Field { path: "lastChangeTime", read: |w, e| change(w, e, |n| n.last_change_time, |b| b.io_last_change_time).map(V::F32),
    set: Some(|w, e, v| { let x: f32 = arg(v)?; set_change(w, e, |n| n.last_change_time = x, |b| b.io_last_change_time = x) }) } }
/// field: IOEntity.lastResetIndex
inventory::submit! { Field { path: "lastResetIndex",
    read: |w, e| ctx::is(w, e, "IOEntity").then(|| V::Int(i64::try_from(last_reset(w, ctx::net_id(w, e))).unwrap_or(i64::MAX))),
    set: Some(|w, e, v| { let x = arg(v)?; ctx::is(w, e, "IOEntity").then_some(()).ok_or(UNMODELLED)?; Ok(set_last_reset(w, ctx::net_id(w, e), x)) }) } }
/// field: IOEntity.lastUpdateBlockedFrame
inventory::submit! { Field { path: "lastUpdateBlockedFrame", read: |w, e| node(w, e).map(|n| V::Int(n.last_update_blocked_frame.into())),
    set: Some(|w, e, v| { let x = arg(v)?; edit(w, e, |n| Some(n.last_update_blocked_frame = x)) }) } }
/// field: IOEntity.lastUpdateTime
inventory::submit! { Field { path: "lastUpdateTime", read: |w, e| node(w, e).map(|n| V::F32(n.last_update_time)),
    set: Some(|w, e, v| { let x = arg(v)?; edit(w, e, |n| Some(n.last_update_time = x)) }) } }

/// field: ANDSwitch.input1Amount
inventory::submit! { Field { path: "input1Amount", read: |w, e| kind(w, e, |k| match k { Kind::And(p) => Some(V::Int(p.input1_amount.into())), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::And(p) => Some(p.input1_amount = x), _ => None }) }) } }
/// field: ANDSwitch.input2Amount
inventory::submit! { Field { path: "input2Amount", read: |w, e| kind(w, e, |k| match k { Kind::And(p) => Some(V::Int(p.input2_amount.into())), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::And(p) => Some(p.input2_amount = x), _ => None }) }) } }
/// field: ORSwitch.input1Amount
inventory::submit! { Field { path: "input1Amount", read: |w, e| kind(w, e, |k| match k { Kind::Or(p) => Some(V::Int(p.input1_amount.into())), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Or(p) => Some(p.input1_amount = x), _ => None }) }) } }
/// field: ORSwitch.input2Amount
inventory::submit! { Field { path: "input2Amount", read: |w, e| kind(w, e, |k| match k { Kind::Or(p) => Some(V::Int(p.input2_amount.into())), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Or(p) => Some(p.input2_amount = x), _ => None }) }) } }
/// field: XORSwitch.input1Amount
inventory::submit! { Field { path: "input1Amount", read: |w, e| kind(w, e, |k| match k { Kind::Xor(p) => Some(V::Int(p.input1_amount.into())), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Xor(p) => Some(p.input1_amount = x), _ => None }) }) } }
/// field: XORSwitch.input2Amount
inventory::submit! { Field { path: "input2Amount", read: |w, e| kind(w, e, |k| match k { Kind::Xor(p) => Some(V::Int(p.input2_amount.into())), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Xor(p) => Some(p.input2_amount = x), _ => None }) }) } }
/// field: XORSwitch.input1Set
inventory::submit! { Field { path: "input1Set", read: |w, e| kind(w, e, |k| match k { Kind::Xor(p) => Some(V::Bool(p.input1_set)), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Xor(p) => Some(p.input1_set = x), _ => None }) }) } }
/// field: XORSwitch.input2Set
inventory::submit! { Field { path: "input2Set", read: |w, e| kind(w, e, |k| match k { Kind::Xor(p) => Some(V::Bool(p.input2_set)), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Xor(p) => Some(p.input2_set = x), _ => None }) }) } }
/// field: XORSwitch.firstRun
inventory::submit! { Field { path: "firstRun", read: |w, e| kind(w, e, |k| match k { Kind::Xor(p) => Some(V::Bool(p.first_run)), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Xor(p) => Some(p.first_run = x), _ => None }) }) } }
/// field: ElectricalCombiner.input1Amount
inventory::submit! { Field { path: "input1Amount", read: |w, e| kind(w, e, |k| match k { Kind::Combiner(a) => Some(V::Int(a[0].into())), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Combiner(a) => Some(a[0] = x), _ => None }) }) } }
/// field: ElectricalCombiner.input2Amount
inventory::submit! { Field { path: "input2Amount", read: |w, e| kind(w, e, |k| match k { Kind::Combiner(a) => Some(V::Int(a[1].into())), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Combiner(a) => Some(a[1] = x), _ => None }) }) } }
/// field: ElectricalCombiner.input3Amount
inventory::submit! { Field { path: "input3Amount", read: |w, e| kind(w, e, |k| match k { Kind::Combiner(a) => Some(V::Int(a[2].into())), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Combiner(a) => Some(a[2] = x), _ => None }) }) } }
/// field: ElectricalBlocker.input1Amount
inventory::submit! { Field { path: "input1Amount", read: |w, e| kind(w, e, |k| match k { Kind::Blocker(p) => Some(V::Int(p.input1_amount.into())), Kind::Rand(p) => Some(V::Int(p.input1_amount.into())), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Blocker(p) => Some(p.input1_amount = x), Kind::Rand(p) => Some(p.input1_amount = x), _ => None }) }) } }
/// field: ElectricalBlocker.input2Amount
inventory::submit! { Field { path: "input2Amount", read: |w, e| kind(w, e, |k| match k { Kind::Blocker(p) => Some(V::Int(p.input2_amount.into())), Kind::Rand(p) => Some(V::Int(p.input2_amount.into())), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Blocker(p) => Some(p.input2_amount = x), Kind::Rand(p) => Some(p.input2_amount = x), _ => None }) }) } }
/// field: ElectricalDFlipFlop.setAmount
inventory::submit! { Field { path: "setAmount", read: |w, e| kind(w, e, |k| match k { Kind::FlipFlop(f) => Some(V::Int(f.set_amount.into())), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::FlipFlop(f) => Some(f.set_amount = x), _ => None }) }) } }
/// field: ElectricalDFlipFlop.resetAmount
inventory::submit! { Field { path: "resetAmount", read: |w, e| kind(w, e, |k| match k { Kind::FlipFlop(f) => Some(V::Int(f.reset_amount.into())), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::FlipFlop(f) => Some(f.reset_amount = x), _ => None }) }) } }
/// field: ElectricalDFlipFlop.toggleAmount
inventory::submit! { Field { path: "toggleAmount", read: |w, e| kind(w, e, |k| match k { Kind::FlipFlop(f) => Some(V::Int(f.toggle_amount.into())), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::FlipFlop(f) => Some(f.toggle_amount = x), _ => None }) }) } }
/// field: TimerSwitch.input1Amount
inventory::submit! { Field { path: "input1Amount", read: |w, e| kind(w, e, |k| match k { Kind::Timer(t) => Some(V::F32(t.input1_amount)), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Timer(t) => Some(t.input1_amount = x), _ => None }) }) } }
/// field: TimerSwitch.timePassed
inventory::submit! { Field { path: "timePassed", read: |w, e| kind(w, e, |k| match k { Kind::Timer(t) => Some(V::F32(t.time_passed)), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Timer(t) => Some(t.time_passed = x), _ => None }) }) } }
/// field: PowerCounter.targetCounterNumber
inventory::submit! { Field { path: "targetCounterNumber", read: |w, e| kind(w, e, |k| match k { Kind::Counter(c) => Some(V::Int(c.target_counter_number.into())), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Counter(c) => Some(c.target_counter_number = x), _ => None }) }) } }
/// field: HBHFSensor.detectedPlayers
inventory::submit! { Field { path: "detectedPlayers", read: |w, e| kind(w, e, |k| match k { Kind::Hbhf(h) => Some(V::Int(h.detected_players.into())), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Hbhf(h) => Some(h.detected_players = x), _ => None }) }) } }

/// field: DoorManipulator.targetDoor
inventory::submit! { Field { path: "targetDoor", read: |w, e| kind(w, e, |k| match k { Kind::DoorManipulator(d) => Some(ent(d.target_door)), Kind::CustomDoor(d) => Some(ent(d.target_door)), _ => None }),
    set: Some(|w, e, v| { let x = ent_arg(v)?; kind_mut(w, e, |k| match k { Kind::DoorManipulator(d) => Some(d.target_door = x), Kind::CustomDoor(d) => Some(d.target_door = x), _ => None }) }) } }
/// field: DoorManipulator.toggle
inventory::submit! { Field { path: "toggle", read: |w, e| kind(w, e, |k| match k { Kind::DoorManipulator(d) => Some(V::Bool(d.toggle)), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::DoorManipulator(d) => Some(d.toggle = x), _ => None }) }) } }

/// field: ElectricBattery.activeDrain
inventory::submit! { Field { path: "activeDrain", read: |w, e| kind(w, e, |k| match k { Kind::Battery(b) => Some(V::Int(b.active_drain.into())), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Battery(b) => Some(b.active_drain = x), _ => None }) }) } }
/// field: ElectricBattery.lastChargeIn
inventory::submit! { Field { path: "lastChargeIn", read: |w, e| kind(w, e, |k| match k { Kind::Battery(b) => Some(V::F32(b.last_charge_in)), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Battery(b) => Some(b.last_charge_in = x), _ => None }) }) } }
/// field: ElectricBattery.lastDischargeCheck
inventory::submit! { Field { path: "lastDischargeCheck", read: |w, e| kind(w, e, |k| match k { Kind::Battery(b) => Some(V::F32(b.last_discharge_check)), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Battery(b) => Some(b.last_discharge_check = x), _ => None }) }) } }
/// field: ElectricBattery.inputHistory
inventory::submit! { Field { path: "inputHistory", read: |w, e| kind(w, e, |k| match k { Kind::Battery(b) => Some(V::Json(b.input_history.clone().into())), _ => None }),
    set: Some(|w, e, v| {
        let x = v.as_array().and_then(|a| a.iter().map(i32::from_value).collect::<Option<Vec<_>>>()).ok_or_else(|| format!("can't decode {v}"))?;
        kind_mut(w, e, |k| match k { Kind::Battery(b) => Some(b.input_history = x), _ => None })
    }) } }
/// field: ElectricGenerator.currentPowergridStage
inventory::submit! { Field { path: "currentPowergridStage", read: |w, e| kind(w, e, |k| match k { Kind::Generator(g) => Some(V::Int(g.current_powergrid_stage.into())), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Generator(g) => Some(g.current_powergrid_stage = x), _ => None }) }) } }
/// field: FuelGenerator.fuelTickRate
inventory::submit! { Field { path: "fuelTickRate", read: |w, e| kind(w, e, |k| match k { Kind::Device(rsf_io::device::Device::FuelGenerator(f)) => Some(V::F32(f.fuel_tick_rate)), _ => None }),
    set: None } }
/// field: BiofuelGenerator.lastProcessTime
inventory::submit! { Field { path: "lastProcessTime", read: |w, e| kind(w, e, |k| match k { Kind::Biofuel(b) => Some(V::F32(b.last_process_time)), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Biofuel(b) => Some(b.last_process_time = x), _ => None }) }) } }
/// field: TeslaCoil.lastDischargeTime
inventory::submit! { Field { path: "lastDischargeTime", read: |w, e| kind(w, e, |k| match k { Kind::Tesla(t) => Some(V::F32(t.last_discharge_time)), _ => None }),
    set: Some(|w, e, v| { let x = arg(v)?; kind_mut(w, e, |k| match k { Kind::Tesla(t) => Some(t.last_discharge_time = x), _ => None }) }) } }

/// field: ElectricWaterWheel.isInWater
inventory::submit! { Field { path: "isInWater", read: |w, e| kind(w, e, |k| match k { Kind::Wheel(x) => Some(V::Bool(x.is_in_water)), _ => None }),
    set: Some(|w, e, v| { let a = arg(v)?; kind_mut(w, e, |k| match k { Kind::Wheel(x) => Some(x.is_in_water = a), _ => None }) }) } }
/// field: ElectricWaterWheel.isInOpenWater
inventory::submit! { Field { path: "isInOpenWater", read: |w, e| kind(w, e, |k| match k { Kind::Wheel(x) => Some(V::Bool(x.is_in_open_water)), _ => None }),
    set: Some(|w, e, v| { let a = arg(v)?; kind_mut(w, e, |k| match k { Kind::Wheel(x) => Some(x.is_in_open_water = a), _ => None }) }) } }
/// field: ElectricWaterWheel.fetchedWaterInfo
inventory::submit! { Field { path: "fetchedWaterInfo", read: |w, e| kind(w, e, |k| match k { Kind::Wheel(x) => Some(V::Bool(x.fetched_water_info)), _ => None }),
    set: Some(|w, e, v| { let a = arg(v)?; kind_mut(w, e, |k| match k { Kind::Wheel(x) => Some(x.fetched_water_info = a), _ => None }) }) } }
/// field: ElectricWaterWheel.topology
inventory::submit! { Field { path: "topology", read: |w, e| kind(w, e, |k| match k { Kind::Wheel(x) => Some(V::Int(x.topology.into())), _ => None }),
    set: Some(|w, e, v| { let a = arg(v)?; kind_mut(w, e, |k| match k { Kind::Wheel(x) => Some(x.topology = a), _ => None }) }) } }
/// field: ElectricWaterWheel.waterFlowDirection
inventory::submit! { Field { path: "waterFlowDirection", read: |w, e| kind(w, e, |k| match k { Kind::Wheel(x) => Some(V::Floats(x.water_flow_direction.to_vec())), _ => None }),
    set: Some(|w, e, v| { let a = v3_arg(v)?; kind_mut(w, e, |k| match k { Kind::Wheel(x) => Some(x.water_flow_direction = a), _ => None }) }) } }
/// field: ElectricWaterWheel.wwm
inventory::submit! { Field { path: "wwm", read: |w, e| kind(w, e, |k| match k { Kind::Wheel(x) => Some(ent(x.wwm)), _ => None }),
    set: Some(|w, e, v| { let a = ent_arg(v)?; kind_mut(w, e, |k| match k { Kind::Wheel(x) => Some(x.wwm = a), _ => None }) }) } }
/// field: ElectricWindmill.cachedHeight
inventory::submit! { Field { path: "cachedHeight", read: |w, e| kind(w, e, |k| match k { Kind::Windmill(x) => Some(V::F32(x.cached_height)), _ => None }),
    set: Some(|w, e, v| { let a = arg(v)?; kind_mut(w, e, |k| match k { Kind::Windmill(x) => Some(x.cached_height = a), _ => None }) }) } }
/// field: SlidingProgressDoor.lastEnergyTime
inventory::submit! { Field { path: "lastEnergyTime", read: |w, e| kind(w, e, |k| match k { Kind::ProgressDoor(d) => Some(V::F32(d.sliding.as_ref()?.last_energy_time)), _ => None }),
    set: Some(|w, e, v| { let a = arg(v)?; kind_mut(w, e, |k| match k { Kind::ProgressDoor(d) => Some(d.sliding.as_mut()?.last_energy_time = a), _ => None }) }) } }
/// field: SlidingProgressDoor.lastServerUpdateTime
inventory::submit! { Field { path: "lastServerUpdateTime", read: |w, e| kind(w, e, |k| match k { Kind::ProgressDoor(d) => Some(V::F32(d.sliding.as_ref()?.last_server_update_time)), _ => None }),
    set: Some(|w, e, v| { let a = arg(v)?; kind_mut(w, e, |k| match k { Kind::ProgressDoor(d) => Some(d.sliding.as_mut()?.last_server_update_time = a), _ => None }) }) } }
/// field: WheelSwitch.rotatorPlayer
inventory::submit! { Field { path: "rotatorPlayer", read: |w, e| kind(w, e, |k| match k { Kind::WheelSwitch(s) => Some(ent(s.rotator)), _ => None }),
    set: Some(|w, e, v| { let a = ent_arg(v)?; kind_mut(w, e, |k| match k { Kind::WheelSwitch(s) => Some(s.rotator = a), _ => None }) }) } }

/// field: FluidSwitch.lastToggleInput
inventory::submit! { Field { path: "lastToggleInput", read: |w, e| kind(w, e, |k| match k { Kind::FluidSwitch(s) => Some(V::Int(s.last_toggle_input.into())), _ => None }),
    set: Some(|w, e, v| { let a = arg(v)?; kind_mut(w, e, |k| match k { Kind::FluidSwitch(s) => Some(s.last_toggle_input = a), _ => None }) }) } }
/// field: FluidSwitch.pumpEnabled
inventory::submit! { Field { path: "pumpEnabled", read: |w, e| kind(w, e, |k| match k { Kind::FluidSwitch(s) => Some(V::Bool(s.pump_enabled)), _ => None }),
    set: Some(|w, e, v| { let a = arg(v)?; kind_mut(w, e, |k| match k { Kind::FluidSwitch(s) => Some(s.pump_enabled = a), _ => None }) }) } }
/// field: FluidSwitch.Flag_PumpPowered
inventory::submit! { Field { path: "Flag_PumpPowered", read: |w, e| kind(w, e, |k| matches!(k, Kind::FluidSwitch(_)).then_some(V::Int(rsf_io::graph::RESERVED6.into()))),
    set: None } }

/// field: LiquidContainer.currentDrainAmount
inventory::submit! { Field { path: "currentDrainAmount", read: |w, e| kind(w, e, |k| match k { Kind::Liquid(l) => Some(V::Int(l.current_drain_amount.into())), _ => None }),
    set: Some(|w, e, v| { let a = arg(v)?; kind_mut(w, e, |k| match k { Kind::Liquid(l) => Some(l.current_drain_amount = a), _ => None }) }) } }
/// field: LiquidContainer.lastOutputDrainUpdate
inventory::submit! { Field { path: "lastOutputDrainUpdate", read: |w, e| kind(w, e, |k| match k { Kind::Liquid(l) => Some(V::F32(l.last_output_drain_update)), _ => None }),
    set: Some(|w, e, v| { let a = arg(v)?; kind_mut(w, e, |k| match k { Kind::Liquid(l) => Some(l.last_output_drain_update = a), _ => None }) }) } }
/// field: LiquidContainer.considerConnectedTo
inventory::submit! { Field { path: "considerConnectedTo", read: |w, e| kind(w, e, |k| match k { Kind::Liquid(l) => Some(ent(l.consider_connected_to)), _ => None }),
    set: Some(|w, e, v| { let a = ent_arg(v)?; kind_mut(w, e, |k| match k { Kind::Liquid(l) => Some(l.consider_connected_to = a), _ => None }) }) } }
/// field: WaterPurifier.purifiedWaterStorage
inventory::submit! { Field { path: "purifiedWaterStorage", read: |w, e| kind(w, e, |k| match k { Kind::Liquid(l) => Some(ent(l.purifier.as_ref()?.storage)), _ => None }),
    set: Some(|w, e, v| { let a = ent_arg(v)?; kind_mut(w, e, |k| match k { Kind::Liquid(l) => Some(l.purifier.as_mut()?.storage = a), _ => None }) }) } }
/// field: LiquidContainer.__sync_WaterLevel
inventory::submit! { Field { path: "__sync_WaterLevel", read: |w, e| sync::<1>(w, e, "LiquidContainer", 0).map(|b| V::Int(b[0].into())),
    set: Some(|w, e, v| { let a: u8 = arg(v)?; set_sync(w, e, "LiquidContainer", 0, [a]) }) } }

/// field: ItemBasedFlowRestrictor.__sync_PassthroughItemId
inventory::submit! { Field { path: "__sync_PassthroughItemId",
    read: |w, e| match &node(w, e)?.kind {
        Kind::FlowRestrictor { gear: Some(g), .. } => Some(V::Int(g.passthrough_item_id.into())),
        Kind::FlowRestrictor { gear: None, .. } => sync::<4>(w, e, "ItemBasedFlowRestrictor", 0).map(|b| V::Int(i32::from_le_bytes(b).into())),
        _ => None,
    },
    set: Some(|w, e, v| {
        let a: i32 = arg(v)?;
        match kind_mut(w, e, |k| Some(restrictor_gear(k)?.passthrough_item_id = a)) {
            Ok(()) => Ok(()),
            Err(_) => set_sync(w, e, "ItemBasedFlowRestrictor", 0, a.to_le_bytes()),
        }
    }) } }
/// field: ItemBasedFlowRestrictor.lastDestroyedItemTimer
inventory::submit! { Field { path: "lastDestroyedItemTimer", read: |w, e| kind(w, e, |k| match k { Kind::FlowRestrictor { gear: Some(g), .. } => Some(V::Int(g.last_destroyed_item_timer.into())), _ => None }),
    set: Some(|w, e, v| { let a = arg(v)?; kind_mut(w, e, |k| Some(restrictor_gear(k)?.last_destroyed_item_timer = a)) }) } }
/// field: Chandelier.__sync_ChandelierLength
inventory::submit! { Field { path: "__sync_ChandelierLength", read: |w, e| sync::<4>(w, e, "Chandelier", 0).map(|b| V::F32(f32::from_le_bytes(b))),
    set: Some(|w, e, v| { let a: f32 = arg(v)?; set_sync(w, e, "Chandelier", 0, a.to_le_bytes()) }) } }

/// field: WaterTreatmentFlowRateBroadcast.receivers
inventory::submit! { Static { path: "WaterTreatmentFlowRateBroadcast.receivers", read: |w| w.get_resource::<IoState>().map_or(V::Null, |s| V::Int(s.io.world.treatment_receivers.into())),
    set: Some(|w, v| { let a = arg(v)?; w.get_resource_or_init::<IoState>().io.world.treatment_receivers = a; Ok(()) }) } }
/// field: RFManager.minFreq
inventory::submit! { Static { path: "RFManager.minFreq", read: |_| V::Int((*crate::deployable::electric::rf::FREQS.start()).into()), set: None } }
/// field: RFManager.maxFreq
inventory::submit! { Static { path: "RFManager.maxFreq", read: |_| V::Int((*crate::deployable::electric::rf::FREQS.end()).into()), set: None } }
