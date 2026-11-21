//! `rsf.pins` `ballista_ticks` (tools/replay `aim_ticks.rs`): `ServerTick`'s dt is wall clock
//! (`RealTimeSinceEx`), so a replay runs a ridden gun's `RotateBallista` where vanilla ran it —
//! between the same two of the rider's `UpdateManualAim` calls, on the pins' clock in between —
//! with vanilla's dt. A moving Ballista's riderless gun runs its owner's `track::GunTicks` by
//! time. Such a gun's own `ServerTick` schedule is off; live play has no pins.

use bevy_ecs::prelude::*;
use serde::Deserialize;

use crate::entity::player::Player;
use crate::gather::pins::SpawnPins;
use crate::vehicle::track::GunTicks;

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

/// Whether a tick stamped `t` (pins' clock) runs this step: on the frame grid anywhere in the
/// stepped frame (vanilla ticked after that frame's packets), else at or before now.
fn due_now(world: &World) -> Option<impl Fn(f64) -> bool + use<>> {
    let now = crate::populate::pinned::clock(world)?;
    let sim = world.resource::<crate::sim::SimTime>().now.as_secs_f64();
    let end = crate::clocks::grid::frame_end(world).map(|e| now + e.as_secs_f64() - sim);
    Some(move |t: f64| end.map_or(t <= now, |e| t < e))
}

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
    let in_frame = due_now(world);
    let mut pins = world.get_resource_mut::<SpawnPins>()?;
    let q = pins.vehicles.ballista_sends.get_mut(&user)?;
    let mut due = 0;
    while let (Some(&t), Some(in_frame)) = (q.front(), in_frame.as_ref())
        && in_frame(t - f64::from(crate::populate::pinned::SEND_LAG))
    {
        q.pop_front();
        due += 1;
    }
    Some(due)
}

/// A riderless gun of a Ballista whose turning ticks the recording pinned (`track::GunTicks`):
/// its due ticks run now, and its own schedule is off.
fn run_owner_due(world: &mut World, gun: Entity) -> bool {
    if crate::vehicle::mount::mounted_on(world, gun).is_some() {
        return false;
    }
    let Some(owner) = super::owner::owner(world, gun).filter(|&o| world.get::<GunTicks>(o).is_some()) else { return false };
    let Some(due) = due_now(world) else { return true };
    let mut dts = Vec::new();
    if let Some(mut q) = world.get_mut::<GunTicks>(owner) {
        while let Some(&(t, dt)) = q.0.front()
            && due(t)
        {
            dts.push(f32::from_bits(dt));
            q.0.pop_front();
        }
    }
    for dt in dts {
        super::server_tick(world, gun, dt);
    }
    true
}

/// Runs `gun`'s pinned ticks due on the pins' clock; false when its ticks are not pinned.
pub fn run_due(world: &mut World, gun: Entity) -> bool {
    let Some(user) = pinned_rider(world, gun) else { return run_owner_due(world, gun) };
    if let (Some(now), Some(due)) = (crate::populate::pinned::clock(world), due_now(world)) {
        for dt in take(world, user, |p, n| due(p.t) && (p.after <= n || p.t + STALL <= now)) {
            super::server_tick(world, gun, dt);
        }
    }
    true
}
