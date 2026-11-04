//! `rsf.pins` `ballista_ticks` (tools/replay `aim_ticks.rs`): `ServerTick`'s dt is wall clock
//! (`RealTimeSinceEx`), so a replay runs a ridden gun's `RotateBallista` where vanilla ran it —
//! between the same two of the rider's `UpdateManualAim` calls, on the pins' clock in between —
//! with vanilla's dt. Such a gun's own `ServerTick` schedule is off; live play has no pins.

use bevy_ecs::prelude::*;
use serde::Deserialize;

use crate::entity::player::Player;
use crate::gather::pins::SpawnPins;

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct TickPin {
    /// Pins' clock seconds.
    pub t: f64,
    /// The rider's `UpdateManualAim` calls before it.
    pub after: u32,
    /// f32 bits.
    pub dt: u32,
}

/// A tick whose input ours never received runs this long after its time anyway.
const STALL: f64 = 0.1;

/// The rider of `gun` when the recording pinned its ticks.
fn pinned_rider(world: &World, gun: Entity) -> Option<u64> {
    let rider = crate::vehicle::mount::mounted_on(world, gun)?;
    let user = world.get::<Player>(rider)?.userid;
    let pins = world.get_resource::<SpawnPins>()?;
    pins.vehicles.ballista_ticks.contains_key(&user.to_string()).then_some(user)
}

/// The dts of `user`'s next pinned ticks while `due(pin, inputs so far)`, consumed.
fn take(world: &mut World, user: u64, due: impl Fn(&TickPin, u32) -> bool) -> Vec<f32> {
    let mut pins = world.resource_mut::<SpawnPins>();
    let v = &mut pins.vehicles;
    let n = v.ballista_inputs.get(&user).copied().unwrap_or(0);
    let mut out = Vec::new();
    if let Some(q) = v.ballista_ticks.get_mut(&user.to_string()) {
        while let Some(&p) = q.front()
            && due(&p, n)
        {
            out.push(f32::from_bits(p.dt));
            q.pop_front();
        }
    }
    out
}

/// Before the rider's next `UpdateManualAim`: every tick vanilla ran before it, now; then counts it.
pub fn before_input(world: &mut World, gun: Entity) {
    let Some(user) = pinned_rider(world, gun) else { return };
    for dt in take(world, user, |p, n| p.after <= n) {
        super::server_tick(world, gun, dt);
    }
    *world.resource_mut::<SpawnPins>().vehicles.ballista_inputs.entry(user).or_default() += 1;
}

/// How many of `gun`'s pinned `SendAimDir` runs are due on the pins' clock, consumed; `None` when
/// its rider's sends are not pinned (the invoke's jitter schedule runs instead).
pub fn sends_due(world: &mut World, gun: Entity) -> Option<usize> {
    let rider = crate::vehicle::mount::mounted_on(world, gun)?;
    let user = world.get::<Player>(rider)?.userid.to_string();
    let now = crate::populate::pinned::clock(world);
    let mut pins = world.get_resource_mut::<SpawnPins>()?;
    let q = pins.vehicles.ballista_sends.get_mut(&user)?;
    let mut due = 0;
    while let (Some(&t), Some(now)) = (q.front(), now)
        && t - f64::from(crate::populate::pinned::SEND_LAG) <= now
    {
        q.pop_front();
        due += 1;
    }
    Some(due)
}

/// Runs `gun`'s pinned ticks due on the pins' clock; false when its ticks are not pinned.
pub fn run_due(world: &mut World, gun: Entity) -> bool {
    let Some(user) = pinned_rider(world, gun) else { return false };
    if let Some(now) = crate::populate::pinned::clock(world) {
        for dt in take(world, user, |p, n| p.t <= now && (p.after <= n || p.t + STALL <= now)) {
            super::server_tick(world, gun, dt);
        }
    }
    true
}
