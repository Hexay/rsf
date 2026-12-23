//! `Sail` flags and wind-blocked cache (Sail.cs:68, 240-290) and `StashContainer`'s hide toggle
//! (StashContainer.cs:96-180; its world side is `deployable::display::stash`). The sail's part is unwired.

use crate::base::flags::{BUSY, RESERVED3, RESERVED5, RESERVED12, RESERVED13, RESERVED14};

fn set(flags: &mut i32, flag: i32, on: bool) {
    *flags = if on { *flags | flag } else { *flags & !flag };
}

/// port: Sail.ResetFlags — one scope: true = changed (a network update).
#[crate::probe::hit]
pub fn sail_reset_flags(flags: &mut i32) -> bool {
    let old = *flags;
    *flags &= !(RESERVED14 | RESERVED3 | RESERVED13 | RESERVED12 | BUSY);
    *flags != old
}

/// port: Sail.CacheIsWindBlocked — lowered sails only (`Reserved3`): `Reserved14` = indoors or
/// `IsLocationWindBlocked(...)` (`wind_blocked`, run only outside). True = flags changed.
#[crate::probe::hit]
pub fn sail_cache_is_wind_blocked(flags: &mut i32, is_outside: bool, wind_blocked: impl FnOnce() -> bool) -> bool {
    if *flags & RESERVED3 == 0 {
        return false;
    }
    let old = *flags;
    let b = !is_outside || wind_blocked();
    set(flags, RESERVED14, b);
    *flags != old
}

/// port: Sail.ServerInit — after the base's. True = flags changed.
#[crate::probe::hit]
pub fn sail_server_init(flags: &mut i32, is_outside: bool, wind_blocked: impl FnOnce() -> bool) -> bool {
    let a = sail_reset_flags(flags);
    let b = sail_cache_is_wind_blocked(flags, is_outside, wind_blocked);
    a | b
}

/// port: Sail.InitShared — after the base's: (re)start `InvokeRandomized(CacheIsWindBlocked, 0, 5, 2)`.
#[crate::probe::hit]
pub fn sail_init_shared() -> (f32, f32, f32) {
    (0.0, 5.0, 2.0)
}

/// `StashContainer`'s toggle state.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Stash {
    pub flags: i32,
    pub last_toggle_time: f32,
    pub limit_networking: bool,
    pub remove_invoking: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StashEffect {
    /// `Invoke(RemoveFromNetworkRange, 3)`.
    InvokeRemoveFromNetworkRange,
    CancelRemoveFromNetworkRange,
    SendNetworkUpdateImmediate,
    /// `Invoke(Decay, 259200)`: killed after three days.
    InvokeDecay,
    SendNetworkUpdate,
}

/// port: StashContainer.ReturnToNetworkRange
#[crate::probe::hit]
pub fn return_to_network_range(s: &mut Stash, out: &mut Vec<StashEffect>) {
    if s.limit_networking {
        s.limit_networking = false;
        out.push(StashEffect::SendNetworkUpdateImmediate);
    }
    s.remove_invoking = false;
    out.push(StashEffect::CancelRemoveFromNetworkRange);
}

/// port: StashContainer.SetHidden — at most once per 3 s (`realtime` = `realtimeSinceStartup`),
/// only on a change of `Reserved5`.
#[crate::probe::hit]
pub fn set_hidden(s: &mut Stash, hidden: bool, realtime: f32) -> Vec<StashEffect> {
    let mut out = Vec::new();
    if realtime - s.last_toggle_time < 3.0 || hidden == (s.flags & RESERVED5 != 0) {
        return out;
    }
    if hidden {
        s.remove_invoking = true;
        out.push(StashEffect::InvokeRemoveFromNetworkRange);
    } else {
        return_to_network_range(s, &mut out);
    }
    s.last_toggle_time = realtime;
    out.push(StashEffect::InvokeDecay);
    set(&mut s.flags, RESERVED5, hidden);
    out.push(StashEffect::SendNetworkUpdate);
    out
}

/// port: StashContainer.ServerInit — after the base's.
#[crate::probe::hit]
pub fn stash_server_init(s: &mut Stash, realtime: f32) -> Vec<StashEffect> {
    set_hidden(s, false, realtime)
}

/// port: StashContainer.InitShared — the visuals' raised offset only (no server state).
#[crate::probe::hit]
pub fn stash_init_shared() {}
