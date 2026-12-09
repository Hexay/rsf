//! The kinetic path (`IOEntity.IOInput`, float energy pushed down the outputs, not the power
//! queue): WheelSwitch cranks it, ProgressDoor / SlidingProgressDoor (monument blast doors) store
//! it and bleed it back. A wheel's rotating player (distance, alive) is the host's: [`ROTATE_CHECK`].

use crate::graph::{Io, RESERVED1, RESERVED4, Send};
use rsf_unity::cast::MonoClamp;
use crate::kind::Kind;
use crate::trace::{float, int, traced};

#[derive(Debug, Clone, PartialEq)]
pub struct ProgressDoor {
    pub stored_energy: f32,
    pub energy_for_open: f32,
    pub seconds_to_close: f32,
    /// SlidingProgressDoor (`None`: a plain ProgressDoor).
    pub sliding: Option<Sliding>,
}

impl Default for ProgressDoor {
    fn default() -> Self {
        Self { stored_energy: 0.0, energy_for_open: 1.0, seconds_to_close: 1.0, sliding: None }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sliding {
    pub open_position: [f32; 3],
    pub closed_position: [f32; 3],
    /// `doorObject.transform.localPosition`.
    pub door_local: [f32; 3],
    pub last_energy_time: f32,
    pub last_server_update_time: f32,
    /// `vehiclePhysBox` exists and its trigger's `ContentsCount` (the host's).
    pub phys_box: Option<i32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WheelSwitch {
    pub rotate_progress: f32,
    pub kinetic_energy_per_sec: f32,
    /// `rotatorPlayer` (net id).
    pub rotator: Option<u64>,
}

impl Default for WheelSwitch {
    fn default() -> Self {
        Self { rotate_progress: 0.0, kinetic_energy_per_sec: 1.0, rotator: None }
    }
}

/// `SlidingProgressDoor.ServerUpdate` (InvokeRepeating 0, 0.1 from Spawn).
pub const SERVER_UPDATE: &str = "ServerUpdate";
/// WheelSwitch invokes.
pub const ROTATE_PROGRESS: &str = "RotateProgress";
pub const POWERED: &str = "Powered";
pub const STOPPED_ROTATING_CHECK: &str = "StoppedRotatingCheck";
/// Host: `RotateProgress`'s rotator test (gone, dead, asleep or > 2 m 2D away → cancel).
pub const ROTATE_CHECK: &str = "WheelSwitch.RotateProgress";
const PROGRESS_TICK_RATE: f32 = 0.1;

fn door(io: &mut Io, id: u64) -> &mut ProgressDoor {
    match &mut io.m(id).kind {
        Kind::ProgressDoor(d) => d,
        k => panic!("{id} is not a ProgressDoor: {k:?}"),
    }
}

fn wheel(io: &mut Io, id: u64) -> &mut WheelSwitch {
    match &mut io.m(id).kind {
        Kind::WheelSwitch(w) => w,
        k => panic!("{id} is not a WheelSwitch: {k:?}"),
    }
}

/// `IOInput` on each connected output in order, `amount` threaded through.
fn push_outputs(io: &mut Io, id: u64, mut amount: f32, own_type: bool) -> f32 {
    for i in 0..io.n(id).outputs.len() {
        let s = &io.n(id).outputs[i];
        let (Some(to), slot) = (s.connected, s.connected_to_slot) else { continue };
        let ty = if own_type { io.n(id).io_type } else { s.ty };
        amount = io_input(io, to, ty as i32, amount, slot);
    }
    amount
}

/// `IOEntity.IOInput`, virtual.
pub fn io_input(io: &mut Io, id: u64, ty: i32, amount: f32, slot: i32) -> f32 {
    match &io.n(id).kind {
        Kind::ProgressDoor(_) => progress_io_input(io, id, ty, amount, slot),
        Kind::WheelSwitch(_) => wheel_io_input(io, id, ty, amount, slot),
        Kind::Tank(_) => crate::tank::io_input(io, id, ty, amount, slot),
        k => {
            k.unported();
            traced(io, "IOEntity.IOInput", Some(id), || vec![("inputType", int(ty)), ("inputAmount", float(amount)), ("slot", int(slot))], |io| {
                push_outputs(io, id, amount, false)
            })
        }
    }
}

/// port: ProgressDoor.IOInput — stores positive energy (all passed on once full), else NoEnergy.
pub fn progress_io_input(io: &mut Io, id: u64, ty: i32, amount: f32, slot: i32) -> f32 {
    traced(io, "ProgressDoor.IOInput", Some(id), || vec![("inputType", int(ty)), ("inputAmount", float(amount)), ("slot", int(slot))], |io| {
        if amount > 0.0 {
            add_energy(io, id, amount);
            let d = door(io, id);
            return if d.stored_energy == d.energy_for_open { amount } else { 0.0 };
        }
        amount
    })
}

/// port: SlidingProgressDoor.AddEnergy
/// port: ProgressDoor.AddEnergy
pub fn add_energy(io: &mut Io, id: u64, amount: f32) {
    let now = io.clock.time;
    let d = door(io, id);
    if let Some(s) = d.sliding.as_mut() {
        s.last_energy_time = now;
    }
    if amount > 0.0 {
        d.stored_energy = (d.stored_energy + amount).mono_clamp(0.0, d.energy_for_open);
    }
}

/// port: ProgressDoor.ResetIOState
pub fn progress_reset_io_state(io: &mut Io, id: u64) {
    traced(io, "ProgressDoor.ResetIOState", Some(id), Vec::new, |io| {
        door(io, id).stored_energy = 0.0;
        update_progress(io, id);
    })
}

/// port: SlidingProgressDoor.Spawn — the 10 Hz ServerUpdate.
pub fn sliding_spawn(io: &mut Io, id: u64) {
    crate::trace::mark("SlidingProgressDoor.Spawn");
    io.invoke_repeating(id, SERVER_UPDATE, 0.0, 0.1);
}

/// port: SlidingProgressDoor.ServerUpdate — a third of a second after the last energy in, bleeds
/// `energyForOpen / secondsToClose` per real second back down the outputs (a vehicle in the
/// pushing box holds it).
pub fn server_update(io: &mut Io, id: u64) {
    traced(io, "SlidingProgressDoor.ServerUpdate", Some(id), Vec::new, |io| {
        let (rt, time) = (io.clock.realtime, io.clock.time);
        let d = door(io, id);
        let Some(s) = d.sliding.as_mut() else { return };
        if s.last_server_update_time == 0.0 {
            s.last_server_update_time = rt;
        }
        let dt = rt - s.last_server_update_time;
        s.last_server_update_time = rt;
        if time > s.last_energy_time + 0.333 {
            let b = d.energy_for_open * dt / d.seconds_to_close;
            let mut give = d.stored_energy.min(b);
            if let Some(Some(contents)) = d.sliding.as_ref().map(|s| s.phys_box)
                && give > 0.0
                && d.stored_energy > 0.0
                && contents > 0
            {
                give = 0.0;
            }
            d.stored_energy = (d.stored_energy - give).mono_clamp(0.0, d.energy_for_open);
            if give > 0.0 {
                push_outputs(io, id, -give, true);
            }
        }
        update_progress(io, id);
    })
}

/// `Vector3.Lerp` (unclamped t is clamped by Unity: t = Clamp01).
fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.mono_clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// port: SlidingProgressDoor.UpdateProgress (ProgressDoor's: a network update) — the door
/// slides to `storedEnergy / energyForOpen`; Reserved1 = it moved more than 1 cm.
pub fn update_progress(io: &mut Io, id: u64) {
    let d = door(io, id).clone();
    let Some(s) = d.sliding.clone() else {
        traced(io, "ProgressDoor.UpdateProgress", Some(id), Vec::new, |io| io.send(id, Send::Update));
        return;
    };
    traced(io, "SlidingProgressDoor.UpdateProgress", Some(id), Vec::new, |io| slide(io, id, &d, &s))
}

fn slide(io: &mut Io, id: u64, d: &ProgressDoor, s: &Sliding) {
    let to = lerp3(s.closed_position, s.open_position, d.stored_energy / d.energy_for_open);
    let delta = [s.door_local[0] - to[0], s.door_local[1] - to[1], s.door_local[2] - to[2]];
    let moved = delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2] > 0.0001;
    if let Some(s) = door(io, id).sliding.as_mut() {
        s.door_local = to;
    }
    let before = io.n(id).flags;
    io.m(id).set(RESERVED1, moved);
    if moved || before != io.n(id).flags {
        io.send(id, Send::Update);
    }
}

/// port: WheelSwitch.IOInput — negative energy unwinds the wheel; electric slot 1 drives it
/// (`Powered` at 10 Hz); passes on all but 1.
pub fn wheel_io_input(io: &mut Io, id: u64, ty: i32, amount: f32, slot: i32) -> f32 {
    traced(io, "WheelSwitch.IOInput", Some(id), || vec![("inputType", int(ty)), ("inputAmount", float(amount)), ("slot", int(slot))], |io| {
        if amount < 0.0 {
            let p = wheel(io, id).rotate_progress;
            set_rotate_progress(io, id, p + amount);
            io.send(id, Send::Update);
        }
        if ty == 0 && slot == 1 {
            if amount == 0.0 {
                io.cancel_invoke(id, POWERED);
            } else {
                io.invoke_repeating(id, POWERED, 0.0, PROGRESS_TICK_RATE);
            }
        }
        crate::base::clamp_f(amount - 1.0, 0.0, amount)
    })
}

/// port: WheelSwitch.SetRotateProgress — Reserved4 while it turns (cleared 0.25 s after).
pub fn set_rotate_progress(io: &mut Io, id: u64, value: f32) {
    traced(io, "WheelSwitch.SetRotateProgress", Some(id), || vec![("newValue", float(value))], |io| {
        let w = wheel(io, id);
        let was = w.rotate_progress;
        w.rotate_progress = value;
        io.m(id).set(RESERVED4, was != value);
        io.send(id, Send::Update);
        io.cancel_invoke(id, STOPPED_ROTATING_CHECK);
        io.invoke_in(id, STOPPED_ROTATING_CHECK, 0.25);
    })
}

/// port: WheelSwitch.StoppedRotatingCheck
pub fn stopped_rotating_check(io: &mut Io, id: u64) {
    traced(io, "WheelSwitch.StoppedRotatingCheck", Some(id), Vec::new, |io| io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED4, false)));
}

/// port: WheelSwitch.BeginRotate — once, by `player`.
pub fn begin_rotate(io: &mut Io, id: u64, player: u64) {
    if io.n(id).has(RESERVED1) {
        return;
    }
    io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED1, true));
    wheel(io, id).rotator = Some(player);
    io.invoke_repeating(id, ROTATE_PROGRESS, 0.0, PROGRESS_TICK_RATE);
}

/// port: WheelSwitch.CancelPlayerRotation (CancelRotate, ResetIOState) — zero down the outputs.
pub fn cancel_player_rotation(io: &mut Io, id: u64) {
    traced(io, "WheelSwitch.CancelPlayerRotation", Some(id), Vec::new, |io| {
        io.cancel_invoke(id, ROTATE_PROGRESS);
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED1, false));
        push_outputs(io, id, 0.0, true);
        wheel(io, id).rotator = None;
    })
}

/// port: WheelSwitch.RotateProgress — past the host's rotator test ([`ROTATE_CHECK`]): a tick of
/// energy down the outputs; all taken → the wheel turns.
pub fn rotate_progress(io: &mut Io, id: u64) {
    let tick = wheel(io, id).kinetic_energy_per_sec * PROGRESS_TICK_RATE;
    if push_outputs(io, id, tick, true) == 0.0 {
        let p = wheel(io, id).rotate_progress;
        set_rotate_progress(io, id, p + 0.1);
    }
    io.send(id, Send::Update);
}

/// port: WheelSwitch.Powered
pub fn powered(io: &mut Io, id: u64) {
    traced(io, "WheelSwitch.Powered", Some(id), Vec::new, |io| {
        let tick = wheel(io, id).kinetic_energy_per_sec * PROGRESS_TICK_RATE;
        push_outputs(io, id, tick, true);
        let p = wheel(io, id).rotate_progress;
        set_rotate_progress(io, id, p + 0.1);
    })
}
