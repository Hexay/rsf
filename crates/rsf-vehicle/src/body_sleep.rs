//! A vehicle rigidbody's PhysX sleep state without its velocities: the wake half of PhysX 4.1.2's
//! rule. Constants and branches: PhysX `DyBodyCoreIntegrator.h` `updateWakeCounter` (the scene's
//! wake-counter reset 20 × 0.02 s; the energy test only below half of it), `NpRigidDynamic.cpp`
//! (`addForce`/`addTorque` autowake on a non-zero vector, raising the counter to the reset) and
//! `ScbBody.h` (`wakeUp` sets it to the reset, `putToSleep` zeroes it). Sleep entry needs the
//! energy test's velocities, so a body past the floor is [`Sleep::Unknown`], never guessed
//! (research/physx-stage14-vehicles.md S14e).

const WAKE_COUNTER_RESET: f32 = 20.0 * 0.02;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sleep {
    Awake,
    Asleep,
    #[default]
    Unknown,
}

/// `wakeCounter`: a lower bound while [`Sleep::Awake`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BodySleep {
    pub state: Sleep,
    pub wake_counter: f32,
}

impl BodySleep {
    /// `Rigidbody.WakeUp`.
    pub fn wake_up(&mut self) {
        self.state = Sleep::Awake;
        self.wake_counter = WAKE_COUNTER_RESET;
    }

    /// A non-zero `AddForce`/`AddTorque` (autowake).
    pub fn add_force(&mut self) {
        self.state = Sleep::Awake;
        self.wake_counter = self.wake_counter.max(WAKE_COUNTER_RESET);
    }

    /// A call that may have woken it (a force ours can't size): asleep is no longer known.
    pub fn maybe_woken(&mut self) {
        if self.state == Sleep::Asleep {
            self.state = Sleep::Unknown;
        }
    }

    /// A call that may have put it to sleep (`Rigidbody.Sleep` on a velocity test).
    pub fn maybe_slept(&mut self) {
        if self.state == Sleep::Awake {
            self.state = Sleep::Unknown;
        }
    }

    /// The step's simulate: the counter only decays at or above half the reset (and dt);
    /// below, the energy test decides.
    pub fn simulate(&mut self, dt: f32) {
        if self.state != Sleep::Awake {
            return;
        }
        if self.wake_counter < WAKE_COUNTER_RESET * 0.5 || self.wake_counter < dt {
            self.state = Sleep::Unknown;
            return;
        }
        self.wake_counter = (self.wake_counter - dt).max(0.0);
    }

    /// `rigidBody.IsSleeping()`; `None` unknown.
    pub fn is_sleeping(&self) -> Option<bool> {
        match self.state {
            Sleep::Awake => Some(false),
            Sleep::Asleep => Some(true),
            Sleep::Unknown => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn awake_through_the_floor_then_unknown() {
        let mut b = BodySleep::default();
        assert_eq!(b.is_sleeping(), None);
        b.add_force();
        let dt = 0.03125;
        let mut awake = 0;
        while b.is_sleeping() == Some(false) {
            b.simulate(dt);
            awake += 1;
        }
        // 7 decays (0.4 → 0.18125), the 8th step is the energy test
        assert_eq!(awake, 8);
        assert_eq!(b.state, Sleep::Unknown);
    }

    #[test]
    fn force_each_step_stays_awake() {
        let mut b = BodySleep::default();
        for _ in 0..100 {
            b.add_force();
            b.simulate(0.03125);
        }
        assert_eq!(b.is_sleeping(), Some(false));
    }
}
