//! SmartAlarm (On follows its input) and SeismicSensor (vibrations from `Notify` within `range`
//! pass on as the vibration level for 3 s while powered).

use crate::base::{self, mark_dirty};
use rsf_unity::cast::MonoClamp;
use crate::device::Device;
use crate::graph::{Io, ON, RESERVED8, Send};
use crate::kind::Kind;
use crate::trace::{int, traced};

/// `SeismicSensor.SetOff` (the 3 s hold).
pub const SET_OFF: &str = "SetOff";
/// `SeismicSensor.MaxRange` (the Notify query radius).
pub const MAX_RANGE: i32 = 30;

#[derive(Debug, Clone, PartialEq)]
pub struct Seismic {
    pub range: i32,
    pub vibration_level: i32,
}

impl Default for Seismic {
    fn default() -> Self {
        Self { range: 30, vibration_level: 0 }
    }
}

/// port: SmartAlarm.IOStateChanged — no base call; BroadcastValueChange and the notification are
/// the Companion app's (not ported).
pub fn alarm_io_state_changed(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "SmartAlarm.IOStateChanged", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        let value = amount > 0;
        if let Kind::Device(Device::SmartAlarm { value: v }) = &mut io.m(id).kind {
            *v = value;
        }
        if value != io.n(id).has(ON) {
            io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(ON, value));
        }
    })
}

fn seismic(io: &mut Io, id: u64) -> Option<&mut Seismic> {
    match &mut io.m(id).kind {
        Kind::Device(Device::Seismic(x)) => Some(x),
        _ => None,
    }
}

fn set_vibration(io: &mut Io, id: u64, level: i32) {
    if let Some(x) = seismic(io, id) {
        x.vibration_level = level;
    }
}

fn vibration(io: &Io, id: u64) -> i32 {
    match &io.n(id).kind {
        Kind::Device(Device::Seismic(x)) => x.vibration_level,
        _ => 0,
    }
}

/// port: SeismicSensor.SetVibrationLevel
pub fn set_vibration_level(io: &mut Io, id: u64, value: i32) {
    traced(io, "SeismicSensor.SetVibrationLevel", Some(id), || vec![("value", int(value))], |io| {
        let num = value as f32;
        if num <= 0.0 {
            set_off(io, id);
            return;
        }
        if num > vibration(io, id) as f32 {
            set_vibration(io, id, rsf_unity::mathf::round_to_int(num));
            io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(ON, true));
            mark_dirty(io, id);
        }
        io.cancel_invoke(id, SET_OFF);
        io.invoke_in(id, SET_OFF, 3.0);
    })
}

/// port: SeismicSensor.SetOff
pub fn set_off(io: &mut Io, id: u64) {
    traced(io, "SeismicSensor.SetOff", Some(id), Vec::new, |io| {
        set_vibration(io, id, 0);
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(ON, false));
        mark_dirty(io, id);
    })
}

/// port: SeismicSensor.SetRange — clamped to 1..=30 (the host sends the network update).
pub fn set_range(io: &mut Io, id: u64, value: i32) {
    traced(io, "SeismicSensor.SetRange", Some(id), || vec![("value", int(value))], |io| {
        if let Some(x) = seismic(io, id) {
            x.range = value.mono_clamp(1, MAX_RANGE);
        }
    })
}

/// port: SeismicSensor.Notify — every powered sensor within `MaxRange` of `pos` whose
/// `range + 0.5` reaches it, in net id order (vanilla: the grid's).
pub fn notify(io: &mut Io, pos: [f32; 3], value: i32) {
    if value == 0 {
        return;
    }
    let max = MAX_RANGE as f32;
    let hits: Vec<u64> = io
        .nodes
        .values()
        .filter(|n| filter_out_sensors(n))
        .filter_map(|n| match &n.kind {
            Kind::Device(Device::Seismic(s)) => {
                let d2: f32 = (0..3).map(|k| (pos[k] - n.pos[k]) * (pos[k] - n.pos[k])).sum();
                let r = s.range as f32 + 0.5;
                (d2 <= max * max && d2 < r * r).then_some(n.id)
            }
            _ => None,
        })
        .collect();
    for id in hits {
        set_vibration_level(io, id, value);
    }
}

/// port: SeismicSensor.FilterOutSensors — a live sensor with `Reserved8` (powered); the kind
/// check is `notify`'s match.
fn filter_out_sensors(n: &crate::node::Node) -> bool {
    !n.destroyed && n.has(RESERVED8)
}

/// port: SeismicSensor.UpdateHasPower
pub fn seismic_update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "SeismicSensor.UpdateHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::update_has_power(io, id, amount, slot);
        if amount == 0 {
            seismic_reset_io_state(io, id);
        }
    })
}

/// port: SeismicSensor.ResetIOState
pub fn seismic_reset_io_state(io: &mut Io, id: u64) {
    traced(io, "SeismicSensor.ResetIOState", Some(id), Vec::new, |io| {
        set_vibration(io, id, 0);
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(ON, false));
    })
}

/// port: SeismicSensor.GetPassthroughAmount
pub fn seismic_get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "SeismicSensor.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        if io.n(id).has(RESERVED8) { vibration(io, id) } else { 0 }
    })
}

/// port: SeismicSensor.Load — `range` from genericInt1; from disk, `SetVibrationLevel(0)`.
pub fn load(io: &mut Io, id: u64, range: i32, from_disk: bool) {
    if let Some(x) = seismic(io, id) {
        x.range = range;
    }
    if from_disk {
        set_vibration_level(io, id, 0);
    }
}
