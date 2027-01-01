//! `HotAirBalloon`'s engine switch and inflation (its fixed step is `boat::balloon_fixed_update`).

use crate::Vehicle;
use crate::env::{Env, traced};
use crate::flags::{ON, RESERVED1};

/// The `ScheduleOff` invoke's method name.
pub const SCHEDULE_OFF: &str = "HotAirBalloon.ScheduleOff";

const RESERVED2: i32 = 0x100;

/// `inflationLevel` and `sinceLastBlast`'s zero time ([`Env::time`]), both saved;
/// `lastFailedDecayPosition` (rsf-server `vehicle::decay`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Balloon {
    pub inflation: f32,
    pub last_blast: f32,
    pub last_failed_decay: [f32; 3],
    /// `currentBuoyancy`, `avgTerrainHeight` and `currentWindVec` ([`crate::balloon_lift`]).
    pub buoyancy: f32,
    pub avg_terrain: f32,
    pub wind: [f32; 3],
    /// `crushTriggers` are active.
    pub crushing: bool,
    /// `balloonColliders` are inactive.
    pub folded: bool,
}

impl Balloon {
    /// port: HotAirBalloon.get_IsFullyInflated()
    pub fn fully_inflated(&self) -> bool {
        self.inflation >= 1.0
    }
}

/// HotAirBalloon.FixedUpdate's inflation, `on` = `IsOn()` after the scope's engine stop: up by
/// `fixedDeltaTime / 10` while on, down while grounded, off and unblasted for 30 s (or
/// waterlogged; `grounded` None: not known, kept); a change wants `Reserved1` (> 0.3) and
/// `Reserved2` (full) and a network update (the scope's, else `SendNetworkUpdate`: true). Then on
/// and full: `sinceLastBlast = 0`.
pub fn inflate(env: &mut dyn Env, v: &mut Vehicle, on: bool, grounded: Option<bool>, want: &mut Vec<(i32, bool)>) -> bool {
    let (dt, now) = (env.fixed_dt(), env.time());
    let b = &mut v.balloon;
    let before = b.inflation;
    if on && !b.fully_inflated() {
        b.inflation = (b.inflation + dt / 10.0).clamp(0.0, 1.0);
    } else if grounded == Some(true) && b.inflation > 0.0 && !on && (now - b.last_blast > 30.0 || env.water_test(v.id)) {
        b.inflation = (b.inflation - dt / 10.0).clamp(0.0, 1.0);
    }
    let changed = before != b.inflation;
    if changed {
        want.extend([(RESERVED1, b.inflation > 0.3), (RESERVED2, b.inflation >= 1.0)]);
    }
    if on && b.fully_inflated() {
        b.last_blast = now;
    }
    changed
}

/// port: HotAirBalloon.EngineSwitch — `On` = the RPC's bit; on, `ScheduleOff` in 60 s, else that
/// invoke cancelled. `OnlyOwnerAccessible` (a vendor's safe area) is not ported: anyone may.
pub fn engine_switch(env: &mut dyn Env, v: &mut Vehicle, on: bool) {
    traced(env, "HotAirBalloon.EngineSwitch", Some(v.id), &[], |env| {
        if on { env.set_flags(v, ON, 0) } else { env.set_flags(v, 0, ON) }
        if v.flags & ON != 0 {
            env.invoke(v.id, SCHEDULE_OFF, 60.0);
        } else {
            env.cancel_invoke(v.id, SCHEDULE_OFF);
        }
    })
}

/// port: HotAirBalloon.ScheduleOff
pub fn schedule_off(env: &mut dyn Env, v: &mut Vehicle) {
    traced(env, "HotAirBalloon.ScheduleOff", Some(v.id), &[], |env| env.set_flags(v, 0, ON))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Flags and the pending invokes only.
    #[derive(Default)]
    struct Stub(Vec<&'static str>);

    impl Env for Stub {
        fn time(&self) -> f32 { 0.0 }
        fn fixed_dt(&self) -> f32 { 0.0625 }
        fn random_range(&mut self, min: f32, _: f32) -> f32 { min }
        fn fuel_item(&mut self, _: u64) -> Option<(i32, i32)> { None }
        fn use_item(&mut self, _: u64, _: i32) -> bool { false }
        fn set_flags(&mut self, v: &mut Vehicle, on: i32, off: i32) { v.flags = (v.flags | on) & !off }
        fn invoke(&mut self, _: u64, m: &'static str, _: f32) { self.0.push(m) }
        fn cancel_invoke(&mut self, _: u64, m: &'static str) { self.0.retain(|&x| x != m) }
        fn client_rpc(&mut self, _: u64, _: &'static str, _: Option<bool>) {}
        fn water_test(&mut self, _: u64) -> bool { false }
        fn speed(&mut self, _: u64) -> f32 { 0.0 }
        fn has_driver(&mut self, _: u64) -> bool { false }
        fn is_driver(&mut self, _: u64, _: u64) -> bool { false }
        fn seat_of(&mut self, _: u64, _: u64) -> Option<(u64, bool)> { None }
        fn flags_scope(&mut self, v: &mut Vehicle, _: i32, on: i32, off: i32) { self.set_flags(v, on, off) }
        fn balloon_state(&mut self, _: u64) -> Option<(bool, bool)> { Some((true, false)) }
    }

    #[test]
    fn fixed_update_sets_grounded_and_equipment_flags() {
        let (mut env, mut v) = (Stub::default(), Vehicle { flags: ON | 0x1_0000, ..Default::default() });
        crate::boat::balloon_fixed_update(&mut env, &mut v);
        assert_eq!(v.flags, 0x8000, "no fuel: off; grounded: Reserved7; upgrade delayed: no Reserved8");
    }

    #[test]
    fn switch_schedules_and_cancels_the_off() {
        let (mut env, mut v) = (Stub::default(), Vehicle::default());
        engine_switch(&mut env, &mut v, true);
        assert!(v.flags & ON != 0 && env.0 == [SCHEDULE_OFF]);
        engine_switch(&mut env, &mut v, false);
        assert!(v.flags & ON == 0 && env.0.is_empty());
        engine_switch(&mut env, &mut v, true);
        schedule_off(&mut env, &mut v);
        assert_eq!(v.flags & ON, 0);
    }
}
