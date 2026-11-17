//! HBHFSensor (BaseDetector): passes on as much power as it sees players. Trigger enter/leave
//! (`OnObjects`/`OnEmpty`) and the count (`CountDetectedPlayers`: privilege, line of sight) are
//! the host's; the 1 s recount is an invoke the host runs with its [`Env`].

use crate::base::{self, mark_dirty};
use crate::env::Env;
use crate::graph::{Io, RESERVED1, RESERVED8, Send};
use crate::kind::Kind;
use crate::trace::{int, traced};
use crate::virt;

#[derive(Debug, Clone, PartialEq)]
pub struct Hbhf {
    pub range: i32,
    pub detected_players: i32,
}

impl Default for Hbhf {
    fn default() -> Self {
        Self { range: 10, detected_players: 0 }
    }
}

/// The recount invoke (`UpdatePassthroughAmountCB`).
pub const UPDATE_PASSTHROUGH: &str = "UpdatePassthroughAmount";

fn h(io: &mut Io, id: u64) -> &mut Hbhf {
    match &mut io.m(id).kind {
        Kind::Hbhf(h) => h,
        k => panic!("{id} is not an HBHFSensor: {k:?}"),
    }
}

/// port: HBHFSensor.GetPassthroughAmount
pub fn get_passthrough_amount(io: &mut Io, id: u64, slot: i32) -> i32 {
    traced(io, "HBHFSensor.GetPassthroughAmount", Some(id), || vec![("outputSlot", int(slot))], |io| {
        let d = h(io, id).detected_players;
        d.min(virt::get_current_energy(io, id))
    })
}

/// port: HBHFSensor.UpdateHasPower — losing power forgets the count.
pub fn update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "HBHFSensor.UpdateHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::update_has_power(io, id, amount, slot);
        if amount == 0 {
            h(io, id).detected_players = 0;
        }
    })
}

/// port: HBHFSensor.UpdatePassthroughAmount — a changed count marks the circuit dirty and plays
/// the up or down effect.
pub fn update_passthrough_amount(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "HBHFSensor.UpdatePassthroughAmount", Some(id), Vec::new, |io| {
        if !io.n(id).has(RESERVED8) {
            return;
        }
        let was = h(io, id).detected_players;
        let now = traced(io, "HBHFSensor.CountDetectedPlayers", Some(id), Vec::new, |_| env.count_detected_players(id));
        h(io, id).detected_players = now;
        if was != now {
            mark_dirty(io, id);
            io.effects.push((id, if now > was { "detectUpEffectPrefab" } else { "detectDownEffectPrefab" }));
        }
    })
}

/// port: BaseDetector.OnObjects — Reserved1 (has contents); powered: `OnDetectorTriggered` (empty
/// on HBHFSensor) and MarkDirty.
pub fn detector_on_contents(io: &mut Io, id: u64, f: &str, has: bool) {
    traced(io, f, Some(id), Vec::new, |io| {
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(RESERVED1, has));
        if io.n(id).has(RESERVED8) {
            mark_dirty(io, id);
        }
    })
}

/// The trigger's first in (`has`) or last out, to the sensor's class.
pub fn on_contents(io: &mut Io, env: &mut dyn Env, id: u64, has: bool) {
    match (&io.n(id).kind, has) {
        (Kind::PressurePad(_), _) => crate::pad::on_contents(io, id, has),
        (Kind::Laser, true) => detector_on_contents(io, id, "BaseDetector.OnObjects", true),
        (Kind::Laser, false) => crate::laser::on_empty(io, id),
        (_, true) => on_objects(io, env, id),
        (_, false) => on_empty(io, env, id),
    }
}

/// port: HBHFSensor.OnObjects — count now, then every second (0.1 s jitter).
pub fn on_objects(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "HBHFSensor.OnObjects", Some(id), Vec::new, |io| {
        detector_on_contents(io, id, "BaseDetector.OnObjects", true);
        update_passthrough_amount(io, env, id);
        io.invoke_randomized(id, UPDATE_PASSTHROUGH, 0.0, 1.0, 0.1);
    })
}

/// port: HBHFSensor.OnEmpty — port: BaseDetector.OnEmpty; a last count, then no more.
pub fn on_empty(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "HBHFSensor.OnEmpty", Some(id), Vec::new, |io| {
        detector_on_contents(io, id, "BaseDetector.OnEmpty", false);
        update_passthrough_amount(io, env, id);
        io.cancel_invoke(id, UPDATE_PASSTHROUGH);
    })
}

/// port: HBHFSensor.SetRange — 2–10 m.
pub fn set_range(io: &mut Io, id: u64, value: i32) {
    traced(io, "HBHFSensor.SetRange", Some(id), || vec![("value", int(value))], |io| {
        h(io, id).range = value.clamp(2, 10);
        io.send(id, Send::Update);
    })
}

/// port: HBHFSensor.SetConfig — include authorized (Reserved3) / others (Reserved4), then the range.
pub fn set_config(io: &mut Io, id: u64, authed: bool, others: bool, range: i32) {
    io.flags_scope(id, Some(Send::Update), |io| {
        let n = io.m(id);
        n.set(crate::graph::RESERVED3, authed);
        n.set(crate::graph::RESERVED4, others);
    });
    set_range(io, id, range);
}
