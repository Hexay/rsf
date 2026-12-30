//! A pinned vehicle's recorded sends that stand for its rigid body (`track`): `UpdateClients` runs
//! and `Reserved7` flips.

use std::collections::VecDeque;

use bevy_ecs::prelude::*;

use crate::base::flags::{self, RESERVED7};
use crate::entity::net_cached::with_query;

/// A replayed vehicle's `UpdateClients` runs: vanilla's, in place of the jittered invoke.
#[derive(Component, Debug, Clone, Default)]
pub struct UpdatePins(pub(super) VecDeque<f64>);

/// Before a step's packets: the pinned runs vanilla sent before those packets came. An invoke goes last in its
/// frame, so such a run is an earlier frame's, whose kick or disconnect was still to come.
pub fn run_before_messages(world: &mut World) {
    if world.resource::<crate::net::Inbox>().0.is_empty() || world.contains_resource::<crate::determinism::start::StartFrame>() {
        return;
    }
    let Some(t) = crate::populate::pinned::clock(world) else { return };
    let lag = world.get_resource::<crate::gather::pins::SpawnPins>().map_or(0.0, |p| p.clocks.frame_lag);
    let mut due: Vec<(u64, Entity, usize)> = updates_by(world, t - lag)
        .into_iter()
        .filter(|&(_, runs)| runs > 0)
        .filter_map(|(e, runs)| Some((world.get::<crate::entity::Networkable>(e)?.id.0, e, runs)))
        .collect();
    due.sort_unstable();
    for (_, e, runs) in due {
        for _ in 0..runs {
            super::update::update_clients(world, e);
        }
    }
}

/// The pinned vehicles' `UpdateClients` runs due now, consumed; vehicles without pins are not
/// listed (they keep their invoke).
pub fn due_updates(world: &mut World) -> Vec<(Entity, usize)> {
    let Some(t) = crate::populate::pinned::clock(world) else { return Vec::new() };
    updates_by(world, t)
}

fn updates_by(world: &mut World, t: f64) -> Vec<(Entity, usize)> {
    with_query::<(Entity, &mut UpdatePins), (), _>(world, |q, world| {
        q.iter_mut(world)
            .map(|(e, mut u)| {
                let n = u.0.iter().take_while(|&&at| at <= t).count();
                u.0.drain(..n);
                (e, n)
            })
            .collect()
    })
}

/// A Ballista's riderless gun `RotateBallista` runs: vanilla's (`ballista::tick_pins`).
#[derive(Component, Debug, Clone, Default)]
pub struct GunTicks(pub VecDeque<(f64, u32)>);

/// Vanilla's `GroundVehicle.GetSpeed` at each fixed step it changed, `(pins'-clock time, speed)`
/// (tools/replay `vehicle_speeds.rs`). Pinned because only PhysX contact jitter sets it: a car wedged against a
/// body reads 1-5 m/s while its poses move 0.05-0.35 m/s (data/repro/car-shove.txt r1), so no
/// recorded pose seeds it, yet it toggles the front/rear hurt triggers and scales their damage
/// (deaths2-carrepel-s31 at 59.737).
#[derive(Component, Debug, Clone, Default)]
pub struct SpeedPins(pub(super) VecDeque<(f64, f32)>);

/// Half a fixed step (16 Hz): a record this far past `now` is the same step's.
const HALF_STEP: f64 = 0.03125;

/// The pinned `GetSpeed` at pins-clock `now`: the latest record by then, held (vanilla records
/// changes only). None before the first: `hurt_tick::speed` falls back to the track's velocity.
pub fn pinned_speed(world: &World, e: Entity) -> Option<f32> {
    let now = crate::populate::pinned::clock(world)?;
    let pins = world.get::<SpeedPins>(e)?;
    pins.0.iter().rev().find(|(t, _)| *t <= now + HALF_STEP).map(|&(_, v)| v)
}

/// A replayed vehicle's `Reserved7` as vanilla's snapshots showed it, `(time, on)`, and the
/// rigidbody's pinned sleep (the last one applied), its unobserved rest (`claim_stationary`), and
/// its `AnyMounted` as vanilla's last fixed step and ours' last frame saw it ([`fixed_mounted`]).
#[derive(Component, Debug, Clone, Default)]
pub struct StationaryPins(pub(super) VecDeque<(f64, bool)>, bool, Option<f64>, [bool; 2]);

/// Vanilla's `rigidBody.IsSleeping()` at ours' now from the tap's `veh_sleep` rows
/// (tools/tap VehicleSleepTap.cs: each VehicleFixedUpdate flip, mounted or not, and every vehicle
/// at a mark): at a SAM scan, the scan's own read (`state:"scan"`); else the latest flip by now;
/// before it, a mark or scan row's value or a flip's opposite. A window
/// with rows but none for `e`: spawned in it and never asleep (`prevSleeping` starts false).
/// None: no rows at all (an older tap).
pub fn tapped_sleeping(world: &World, e: Entity) -> Option<bool> {
    let rows = &world.get_resource::<crate::gather::pins::SpawnPins>()?.clocks.veh_sleep;
    if rows.is_empty() {
        return None;
    }
    let id = world.get::<crate::entity::Networkable>(e)?.id.0;
    let Some(q) = rows.get(&id.to_string()).filter(|_| crate::entity::id_pins::vanilla_rows(world, id)) else { return Some(false) };
    let now = crate::determinism::start::time(world);
    let off = |t: &crate::clocks::pins::Tick| t.tt.map(|b| (f32::from_bits(b) - now).abs());
    let scan = q.iter().filter(|t| t.state.as_deref() == Some("scan")).filter_map(|t| Some((off(t)?, t.on))).filter(|(d, _)| *d <= SCAN_MATCH);
    if let Some((_, on)) = scan.min_by(|a, b| a.0.total_cmp(&b.0)) {
        return on;
    }
    if let Some(last) = q.iter().rev().find(|t| t.state.as_deref() != Some("scan") && t.tt.is_some_and(|b| f32::from_bits(b) <= now)) {
        return last.on;
    }
    let first = q.front()?;
    first.on.map(|on| if first.state.is_some() { on } else { !on })
}

/// A scan row this close to ours' scan is that scan's read: ours' frame grid lands within a
/// frame of vanilla's on the same due.
const SCAN_MATCH: f32 = 0.02;

/// A replayed body's `rigidBody.IsSleeping()` from `Reserved7` (= sleep && !AnyMounted; the
/// pinned flips, else the single pin's flag): set is asleep, clear is awake while riderless. None:
/// unpinned, or clear under a rider (the rider hides it: `engine::pinned_wake`'s model decides).
pub fn body_sleeping(world: &World, e: Entity) -> Option<bool> {
    let stationary = match world.get::<StationaryPins>(e) {
        Some(p) => p.1,
        None => world.get::<super::track::Track>(e).map(|_| flags::has(world, e, RESERVED7))?,
    };
    (stationary || !any_mounted(world, e)).then_some(stationary)
}

/// Vanilla's last pose send to its `Reserved7` sleep snapshot (drive repro r7: 0.040–0.044 s, 8 flips).
const REST_SLEEP: f64 = 0.04;

/// Takes a claimed vehicle's pins. The first is its state when first seen (a viewer streaming
/// it in, its spawn snapshot), not a flip: set without a send. A track ending awake goes back to
/// sleep `REST_SLEEP` after its last pose (`last_step`) when it was seen asleep before, without a
/// send: no viewer saw it (vanilla's end saves have it asleep; vehicles4's RHIB viewer got no
/// update). One never seen asleep stays awake (mount-dpvshallow's fresh taxi), and so does one
/// still sending poses at the end save (`last_step` `None`; itemact-throw-s31's snowmobile).
pub fn claim_stationary(world: &mut World, e: Entity, mut pins: VecDeque<(f64, bool)>, last_step: Option<Option<f64>>) {
    let rest = last_step.and_then(|last| pins.back().filter(|s| !s.1 && pins.iter().any(|s| s.1)).map(|s| s.0.max(last.unwrap_or(s.0)) + REST_SLEEP));
    let Some((_, on)) = pins.pop_front() else { return };
    flags::set_local(world, e, RESERVED7, on);
    if !pins.is_empty() || rest.is_some() {
        let mounted = any_mounted(world, e);
        world.entity_mut(e).insert(StationaryPins(pins, on, rest, [mounted; 2]));
    }
}

/// port: BaseVehicle.VehicleFixedUpdate's `Reserved7 = DetermineIfStationary()`
/// (`rigidBody.IsSleeping() && !AnyMounted()`) for pinned bodies: ours has no rigidbody, so the
/// sleep is vanilla's flips replayed; a mount clears it at the first fixed step after the mount's
/// frame ([`fixed_mounted`]), so a viewer drained in that frame still gets it set (clans-roles-s18
/// #73's horse: the rider's later drain gets the clear, both sends in one update).
#[crate::probe::hit]
pub fn apply_stationary(world: &mut World) {
    let Some(t) = crate::populate::pinned::clock(world) else { return };
    let lag = f64::from(crate::populate::pinned::SEND_LAG);
    let pinned: Vec<(Entity, Option<bool>, bool, bool)> = with_query::<(Entity, &mut StationaryPins, Option<&super::track::Track>), (), _>(world, |q, world| {
        q.iter_mut(world)
            .map(|(e, mut p, track)| {
                // a pin is the send's capture stamp: vanilla flipped in that send's frame (SEND_LAG);
                // one stamped on a pending snapshot step rides that step's update (combat5-rad-s9 #60)
                let early = |s: &(f64, bool)| s.0 <= t || !track.is_some_and(|k| k.snapshot_at(s.0));
                let n = p.0.iter().take_while(|s| s.0 - lag <= t && early(s)).count();
                let flip = p.0.drain(..n).next_back().map(|s| s.1);
                let rest = n == 0 && p.0.is_empty() && p.2.is_some_and(|r| r <= t);
                if rest {
                    (p.1, p.2) = (true, None);
                }
                (e, flip, p.1, rest)
            })
            .collect()
    });
    for (e, flip, mut sleeping, rest) in pinned {
        let mounted = any_mounted(world, e);
        let stepped = fixed_mounted(world, e, mounted);
        // its own body decides (`engine::env::stationary`)
        #[cfg(feature = "physx")]
        if crate::item_physics::physx::cars::start(world, e).is_some() {
            continue;
        }
        if rest {
            flags::set_local(world, e, RESERVED7, !stepped);
            continue;
        }
        let mut blip = false;
        // A clear while ours has a rider is AnyMounted's, not the body waking.
        if let Some(on) = flip.filter(|&on| on || !mounted) {
            blip = on == sleeping;
            sleeping = on;
            if let Some(mut p) = world.get_mut::<StationaryPins>(e) {
                p.1 = on;
            }
        }
        flags::set(world, e, RESERVED7, sleeping && !stepped);
        // a repeated pin: the body flipped and back between two sends, each a SendNetworkUpdate
        if blip {
            world.entity_mut(e).insert(crate::entity::NetworkDirty);
        }
    }
}

/// `AnyMounted` as vanilla's last `VehicleFixedUpdate` read it, `live` being ours' now: vanilla's
/// fixed steps precede the frame's messages and this runs after them, so a step reads the mounts as
/// the frame before left them.
fn fixed_mounted(world: &mut World, e: Entity, live: bool) -> bool {
    let stepped = crate::clocks::fixed::due_steps(world) > 0;
    let Some(mut p) = world.get_mut::<StationaryPins>(e) else { return live };
    if stepped {
        p.3[0] = p.3[1];
    }
    p.3[1] = live;
    p.3[0]
}

/// `BaseVehicle.AnyMounted`: its `InUse` (`mount::update_mount_flags`). ModularCar's
/// `DetermineIfStationary` is the pose unchanged since the last step, riders or not.
fn any_mounted(world: &World, vehicle: Entity) -> bool {
    super::base_vehicle::any_mounted(world, vehicle) && !super::prefab(world, vehicle).is_some_and(|i| i.is("ModularCar"))
}
