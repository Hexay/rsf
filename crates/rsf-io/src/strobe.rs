//! StrobeLight: input 0 (level), 1 (on pulse) and 2 (off pulse) set strobing, as do the
//! SetStrobe / SetStrobeSpeed RPCs; speed flags R9–R11. While on it decays itself every 10 s
//! (the host's `Hurt`). Consumes nothing.

use crate::graph::{Io, ON, RESERVED9, Send};
use crate::kind::Kind;
use crate::trace::{flag, int, traced};

const RESERVED10: i32 = 0x40000;
const RESERVED11: i32 = 0x80000;

/// Invoke (vanilla's bare name) and host request: `StrobeLight.SelfDamage` (`Hurt(burnRate / lifeTimeSeconds *
/// MaxHealth(), Decay, this, useProtection: false)`; [`self_damage`]).
pub const SELF_DAMAGE: &str = "SelfDamage";

#[derive(Debug, Clone, PartialEq)]
pub struct Strobe {
    pub current_speed: i32,
    pub burn_rate: f32,
    pub life_time_seconds: f32,
}

impl Default for Strobe {
    fn default() -> Self {
        Self { current_speed: 1, burn_rate: 10.0, life_time_seconds: 21600.0 }
    }
}

fn st(io: &mut Io, id: u64) -> Option<&mut Strobe> {
    match &mut io.m(id).kind {
        Kind::Strobe(x) => Some(x),
        _ => None,
    }
}

/// The SelfDamage amount's factor: `burnRate / lifeTimeSeconds` (times `MaxHealth()`).
pub fn self_damage(io: &mut Io, id: u64) -> f32 {
    st(io, id).map_or(0.0, |x| x.burn_rate / x.life_time_seconds)
}

/// port: StrobeLight.UpdateHasPower
pub fn update_has_power(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "StrobeLight.UpdateHasPower", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        crate::base::update_has_power(io, id, amount, slot);
        let strobe = match slot {
            0 => amount > 0,
            1 | 2 if amount == 0 => return,
            1 => true,
            _ => false,
        };
        set_strobe(io, id, strobe);
    })
}

/// port: StrobeLight.SetStrobe(Boolean) — also the RPC's body.
pub fn set_strobe(io: &mut Io, id: u64, on: bool) {
    traced(io, "StrobeLight.SetStrobe", Some(id), || vec![("wantsOn", flag(on))], |io| {
        server_enable_strobing(io, id, on);
        if on {
            update_speed_flags(io, id, Some(Send::Update));
        }
    })
}

/// port: StrobeLight.SetStrobeSpeed — the RPC's body.
pub fn set_strobe_speed(io: &mut Io, id: u64, speed: i32) {
    if let Some(x) = st(io, id) {
        x.current_speed = speed;
    }
    update_speed_flags(io, id, Some(Send::Update));
}

/// port: StrobeLight.UpdateSpeedFlags — `None`: a local scope.
fn update_speed_flags(io: &mut Io, id: u64, mode: Option<Send>) {
    crate::trace::mark("StrobeLight.UpdateSpeedFlags");
    let c = st(io, id).map_or(1, |x| x.current_speed);
    io.flags_scope(id, mode, |io| {
        let n = io.m(id);
        n.set(RESERVED9, c == 1);
        n.set(RESERVED10, c == 2);
        n.set(RESERVED11, c == 3);
    });
}

/// port: StrobeLight.ServerEnableStrobing
pub fn server_enable_strobing(io: &mut Io, id: u64, on: bool) {
    traced(io, "StrobeLight.ServerEnableStrobing", Some(id), || vec![("wantsOn", flag(on))], |io| {
        io.flags_scope(id, None, |io| {
            let n = io.m(id);
            n.set(RESERVED9 | RESERVED10 | RESERVED11, false);
            n.set(ON, on);
            update_speed_flags(io, id, None);
        });
        io.send(id, Send::Immediate);
        if on {
            io.invoke_randomized(id, SELF_DAMAGE, 0.0, 10.0, 0.1);
        } else {
            io.cancel_invoke(id, SELF_DAMAGE);
        }
    })
}
