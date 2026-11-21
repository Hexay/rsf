//! A player boat's propulsion pieces: `Sail` (lower/raise over `LowerDuration`/`RaiseDuration`,
//! thrust while blowing) and `SmallEngine` (on/off, fuel per fixed step through its own
//! `EntityFuelSystem`).

use crate::env::{Env, traced};
use crate::fuel::{self, FuelSystem};

/// `BaseEntity.Flags` the pieces use.
pub mod flag {
    pub const ON: i32 = 0x2;
    pub const BROKEN: i32 = 0x1000;
    pub const BUSY: i32 = 0x2000;
    /// Sail `Lowered`; SmallEngine `InReverse`.
    pub const RESERVED3: i32 = 0x200;
    /// SmallEngine `HasFuel`.
    pub const RESERVED4: i32 = 0x400;
    pub const LOWERING: i32 = 0x20_0000;
    pub const RAISING: i32 = 0x40_0000;
    pub const WIND_BLOCKED: i32 = 0x400_0000;
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sail {
    pub id: u64,
    pub flags: i32,
    /// `maxThrust × MaxThrustMultiplier`
    pub max_thrust: f32,
    pub lower_duration: f32,
    pub raise_duration: f32,
    /// `timeUntilLoweredRaised`'s stored `Time.time`.
    pub until: f32,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SmallEngine {
    pub id: u64,
    pub flags: i32,
    pub max_thrust: f32,
    pub reverse_speed_ratio: f32,
    pub fuel_per_sec: f32,
    pub fuel: FuelSystem,
}

fn has(flags: i32, f: i32) -> bool {
    flags & f != 0
}

impl Sail {
    pub fn lowered(&self) -> bool {
        has(self.flags, flag::RESERVED3)
    }

    pub fn lowering(&self) -> bool {
        has(self.flags, flag::LOWERING)
    }

    pub fn raising(&self) -> bool {
        has(self.flags, flag::RAISING)
    }

    fn blowing(&self) -> bool {
        (self.lowered() || self.lowering() || self.raising()) && !has(self.flags, flag::WIND_BLOCKED)
    }

    /// port: Sail.CurrentThrust
    pub fn current_thrust(&self, now: f32) -> f32 {
        if !self.blowing() {
            return 0.0;
        }
        let left = (self.until as f64 - now as f64) as f32 as f64;
        let max = self.max_thrust as f64;
        if self.lowering() {
            return ((self.lower_duration as f64 - left) / self.lower_duration as f64 * max) as f32;
        }
        if self.raising() {
            return (left / self.raise_duration as f64 * max) as f32;
        }
        self.max_thrust
    }
}

/// port: Sail.Lower — `CanBeLowered` (an interactable boat, not busy, not lowered; the player's
/// boat-lock auth is not modelled: no locks), then Busy + Lowering and `OnFullyLowered` after
/// `LowerDuration`.
pub fn sail_lower(env: &mut dyn Env, s: &mut Sail, interactable: bool) {
    traced(env, "Sail.Lower", Some(s.id), &[], |env| {
        if !interactable || has(s.flags, flag::BUSY) || s.lowered() {
            return;
        }
        s.flags |= flag::BUSY | flag::LOWERING;
        env.cancel_invoke(s.id, "OnFullyLowered");
        s.until = (env.time() as f64 + s.lower_duration as f64) as f32;
        env.invoke(s.id, "OnFullyLowered", s.lower_duration);
    })
}

/// port: Sail.Raise (not instant) — `CanBeRaised`, then Busy + Raising and `OnFullyRaised` after
/// `RaiseDuration`.
pub fn sail_raise(env: &mut dyn Env, s: &mut Sail, interactable: bool) {
    traced(env, "Sail.Raise", Some(s.id), &[], |env| {
        if !interactable || has(s.flags, flag::BUSY) || !s.lowered() {
            return;
        }
        s.flags |= flag::BUSY | flag::RAISING;
        env.cancel_invoke(s.id, "OnFullyRaised");
        s.until = (env.time() as f64 + s.raise_duration as f64) as f32;
        env.invoke(s.id, "OnFullyRaised", s.raise_duration);
    })
}

impl SmallEngine {
    pub fn is_on(&self) -> bool {
        has(self.flags, flag::ON)
    }

    pub fn in_reverse(&self) -> bool {
        has(self.flags, flag::RESERVED3)
    }

    /// port: SmallEngine.CurrentThrust
    pub fn current_thrust(&self) -> f32 {
        if self.is_on() { self.max_thrust } else { 0.0 }
    }

    /// `ReverseMod`
    pub fn reverse_mod(&self) -> f32 {
        -self.reverse_speed_ratio
    }
}

/// port: SmallEngine.TurnOn()
pub fn engine_turn_on(env: &mut dyn Env, e: &mut SmallEngine) {
    traced(env, "SmallEngine.TurnOn", Some(e.id), &[], |_| e.flags |= flag::ON)
}

/// port: SmallEngine.TurnOff()
pub fn engine_turn_off(env: &mut dyn Env, e: &mut SmallEngine) {
    traced(env, "SmallEngine.TurnOff", Some(e.id), &[], |_| e.flags &= !flag::ON)
}

/// port: SmallEngine.TryUseFuel — off: false. A dry tank sets `Reserved4` (vanilla's quirk: the
/// `HasFuel` flag goes on) and turns it off; the burn runs either way.
pub fn engine_try_use_fuel(env: &mut dyn Env, e: &mut SmallEngine) -> bool {
    traced(env, "SmallEngine.TryUseFuel", Some(e.id), &[], |env| {
        if !e.is_on() {
            return false;
        }
        if !fuel::has_fuel(env, &mut e.fuel, false) {
            e.flags |= flag::RESERVED4;
            if e.is_on() {
                engine_turn_off(env, e);
            }
        }
        let dt = env.fixed_dt();
        fuel::try_use_fuel(env, &mut e.fuel, dt, e.fuel_per_sec);
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sail_thrust_ramps() {
        let mut s = Sail { max_thrust: 2500.0, lower_duration: 2.5, raise_duration: 2.5, until: 12.0, ..Default::default() };
        assert_eq!(s.current_thrust(10.0), 0.0);
        s.flags = flag::LOWERING;
        assert_eq!(s.current_thrust(11.0), 1500.0);
        s.flags = flag::RAISING;
        assert_eq!(s.current_thrust(11.0), 1000.0);
        s.flags = flag::RESERVED3;
        assert_eq!(s.current_thrust(11.0), 2500.0);
        s.flags |= flag::WIND_BLOCKED;
        assert_eq!(s.current_thrust(11.0), 0.0);
    }
}
