//! Igniter: On, with the `IgniteInRange` repeat, while powered and `CanIgnite` (health ≥ 10 %:
//! the host's, mirrored into `can_ignite`); the ignite itself is the host's.

use crate::base;
use crate::graph::{Io, ON, Send};
use crate::kind::Kind;
use crate::trace::{int, traced};

/// Host invoke: `Igniter.IgniteInRange`.
pub const IGNITE_IN_RANGE: &str = "Igniter.IgniteInRange";

#[derive(Debug, Clone, PartialEq)]
pub struct Igniter {
    /// `PowerConsumption`
    pub consumption: i32,
    /// `IgniteStartDelay`
    pub start_delay: f32,
    /// `IgniteFrequency`
    pub frequency: f32,
    /// `CanIgnite()` (`healthFraction >= 0.1`)
    pub can_ignite: bool,
}

impl Default for Igniter {
    fn default() -> Self {
        Igniter { consumption: 2, start_delay: 0.0, frequency: 1.0, can_ignite: true }
    }
}

fn get(io: &Io, id: u64) -> Igniter {
    match &io.n(id).kind {
        Kind::Igniter(x) => x.clone(),
        _ => Igniter::default(),
    }
}

/// port: Igniter.UpdateFromInput
pub fn update_from_input(io: &mut Io, id: u64, amount: i32, slot: i32) {
    traced(io, "Igniter.UpdateFromInput", Some(id), || vec![("inputAmount", int(amount)), ("inputSlot", int(slot))], |io| {
        base::update_from_input(io, id, amount, slot);
        let x = get(io, id);
        io.flags_scope(id, Some(Send::Update), |io| {
            if amount >= x.consumption && x.can_ignite {
                io.invoke_repeating(id, IGNITE_IN_RANGE, x.start_delay, x.frequency);
                io.m(id).set(ON, true);
                return;
            }
            if io.is_invoking(id, IGNITE_IN_RANGE) {
                io.cancel_invoke(id, IGNITE_IN_RANGE);
            }
            io.m(id).set(ON, false);
        })
    })
}

/// port: Igniter.DesiredPower
pub fn desired_power(io: &mut Io, id: u64, input: i32) -> i32 {
    traced(io, "Igniter.DesiredPower", Some(id), || vec![("inputIndex", int(input))], |io| {
        if get(io, id).can_ignite { base::desired_power(io, id, input) } else { 0 }
    })
}

/// The host's health after a hurt or repair. port: Igniter.OnRepair — able again: the circuit
/// re-runs; after `IgniteInRange`'s own hurt (`after_ignite`) a broken one re-runs it too.
pub fn set_can_ignite(io: &mut Io, id: u64, can: bool, after_ignite: bool) {
    let Some(Kind::Igniter(x)) = io.nodes.get_mut(&id).map(|n| &mut n.kind) else { return };
    let was = std::mem::replace(&mut x.can_ignite, can);
    if (can && !was && !after_ignite) || (!can && after_ignite) {
        base::send_changed_to_root(io, id, true);
    }
}
