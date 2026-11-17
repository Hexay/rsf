//! SpookySpeaker: any power update on input 0 turns it on, on input 1 off (the amount is not
//! read); while on it asks the host for `PlaySpookySound` every `soundSpacing` s (± rand) and
//! turns itself off after 2 h. Consumes nothing.

use crate::graph::{Io, ON, Send};
use crate::kind::Kind;
use crate::trace::{int, traced};

/// Invoke and host request: `SpookySpeaker.SendPlaySound` (`ClientRPC PlaySpookySound`).
pub const SEND_PLAY_SOUND: &str = "SpookySpeaker.SendPlaySound";
pub const DELAYED_OFF: &str = "SpookySpeaker.DelayedOff";

#[derive(Debug, Clone, PartialEq)]
pub struct Spooky {
    pub sound_spacing: f32,
    pub sound_spacing_rand: f32,
}

impl Default for Spooky {
    fn default() -> Self {
        Self { sound_spacing: 12.0, sound_spacing_rand: 5.0 }
    }
}

/// port: SpookySpeaker.UpdateHasPower
pub fn update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "SpookySpeaker.UpdateHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        crate::base::update_has_power(io, id, amount, slot);
        if slot == 1 {
            set_target_state(io, id, false);
        }
        if slot == 0 {
            set_target_state(io, id, true);
        }
    })
}

/// port: SpookySpeaker.SetTargetState — also the `SetWantsOn` RPC's body.
pub fn set_target_state(io: &mut Io, id: u64, on: bool) {
    io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(ON, on));
    update_invokes(io, id);
}

/// port: SpookySpeaker.UpdateInvokes — also its PostServerLoad.
pub fn update_invokes(io: &mut Io, id: u64) {
    let Kind::Spooky(x) = &io.n(id).kind else { return };
    let (spacing, rand) = (x.sound_spacing, x.sound_spacing_rand);
    if io.n(id).has(ON) {
        io.invoke_randomized(id, SEND_PLAY_SOUND, spacing, spacing, rand);
        io.invoke_in(id, DELAYED_OFF, 7200.0);
    } else {
        io.cancel_invoke(id, SEND_PLAY_SOUND);
        io.cancel_invoke(id, DELAYED_OFF);
    }
}

/// port: SpookySpeaker.DelayedOff — the flag alone: the sound invoke keeps running.
pub fn delayed_off(io: &mut Io, id: u64) {
    io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(ON, false));
}

/// Every speaker's `PostServerLoad` (`UpdateInvokes` on the restored flags).
pub fn post_server_load(io: &mut Io) {
    let ids: Vec<u64> = io.nodes.values().filter(|n| matches!(n.kind, Kind::Spooky(_))).map(|n| n.id).collect();
    for id in ids {
        update_invokes(io, id);
    }
}
