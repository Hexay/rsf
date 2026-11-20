//! The harbor visit: approach (the harbor's `BasePath` nodes at their `maxVelocityOnApproach`),
//! docking (flags, the leave timers, a loot refresh), leaving, the approach's end; the horn.
//! Not ported: the harbor cranes and containers (`HarborCraneContainerPickup`,
//! `CargoShipContainerDestination`, `ClearAllHarborEntitiesOnShip`) and `HarborProximityManager`.

use bevy_ecs::prelude::*;
use rsf_plugins::Hook;

use super::data::CargoData;
use super::{CargoShip, Convars, Timer, cancel, loot, movement, timer, with_ship};
use crate::base::flags::{self, RESERVED1, RESERVED2, RESERVED3, RESERVED4};

/// port: CargoShip.get_HasFinishedDocking
#[crate::probe::hit(vector = super::vector::has_finished_docking)]
pub fn finished_docking(world: &World, s: &CargoShip) -> bool {
    !world.resource::<Convars>().should_dock || s.dock_count == world.resource::<CargoData>().harbors.len() as i32
}

/// port: CargoShip.PlayHorn — the third call cancels the repeating horn.
#[crate::probe::hit]
pub fn horn(world: &mut World, e: Entity, s: &mut CargoShip) {
    crate::deployable::ctx::rpc_group(world, e, "DoHornSound", crate::deployable::ctx::Args::new());
    s.horn_count += 1;
    if s.horn_count >= 3 {
        s.horn_count = 0;
        cancel(world, e, Timer::PlayHorn);
    }
}

pub fn play_horn(world: &mut World, e: Entity) {
    with_ship(world, e, |w, s| horn(w, e, s));
}

/// port: CargoShip.StartHarborApproach
#[crate::probe::hit]
pub fn start_harbor_approach(world: &mut World, e: Entity, s: &mut CargoShip) {
    if crate::plugins::event_hooks::one(world, Hook::OnCargoShipHarborApproach, e) {
        return;
    }
    horn(world, e, s);
    s.approaching = true;
    s.dock_count += 1;
    s.look_ahead = false;
}

/// port: CargoShip.AdvanceHarborApproach
#[crate::probe::hit]
pub fn advance_harbor_approach(world: &mut World, e: Entity, s: &mut CargoShip) {
    let nodes = world.resource::<CargoData>().harbors[s.harbor_index as usize].nodes.clone();
    if ((s.harbor_node + 1) as usize) < nodes.len() {
        s.harbor_node += 1;
    }
    s.look_ahead = true;
    if nodes[s.harbor_node as usize].1 == 0.0 {
        on_arrived_at_harbor(world, e, s);
    }
}

/// port: CargoShip.OnArrivedAtHarbor — docked; the crane delay draw (cranes not ported), the
/// leave timers, a loot round, the harbor flag.
#[crate::probe::hit]
fn on_arrived_at_harbor(world: &mut World, e: Entity, s: &mut CargoShip) {
    let c = *world.resource::<Convars>();
    flags::set(world, e, RESERVED1, true);
    let k = |f: f32| (f64::from(c.dock_time) * f64::from(f)) as f32;
    let _ = crate::rand::range(world, "CargoShip.OnArrivedAtHarbor", k(0.05), k(0.1));
    timer(world, e, Timer::PreHarborLeaveHorn, c.dock_time - 60.0);
    if c.refresh_loot_on_dock {
        loot::respawn_loot(world, e, s);
    }
    match s.harbor_index {
        0 => flags::set(world, e, RESERVED3, true),
        1 => flags::set(world, e, RESERVED4, true),
        _ => {}
    }
    timer(world, e, Timer::LeaveHarbor, c.dock_time);
    crate::plugins::event_hooks::one(world, Hook::OnCargoShipHarborArrived, e);
}

/// port: CargoShip.LeaveHarbor
#[crate::probe::hit]
pub fn leave_harbor(world: &mut World, e: Entity) {
    with_ship(world, e, |world, s| {
        horn(world, e, s);
        flags::set(world, e, RESERVED1, false);
        flags::set(world, e, RESERVED2, true);
        s.harbor_node += 1;
    });
    crate::plugins::event_hooks::one(world, Hook::OnCargoShipHarborLeave, e);
}

/// port: CargoShip.EndHarborApproach — back on the patrol path; when every harbor is done,
/// StartEgress after the event's or the crates' time.
#[crate::probe::hit]
pub fn end_harbor_approach(world: &mut World, e: Entity, s: &mut CargoShip) {
    horn(world, e, s);
    s.approaching = false;
    s.harbor_node = 0;
    s.target_node = movement::closest_node(world, s.pos);
    if finished_docking(world, s) {
        let at = loot::event_time_remaining(world, s).max(loot::time_remaining_from_crates(world, e));
        timer(world, e, Timer::StartEgress, at);
    }
}

/// port: CargoShip.TriggeredEventSpawnDockingTest — five patrol nodes before the harbor's
/// approach node, facing its first node.
#[crate::probe::hit]
pub fn docking_test(world: &mut World, e: Entity, index: usize) -> bool {
    let harbors = world.resource::<CargoData>().harbors.len();
    if harbors == 0 || !world.resource::<Convars>().should_dock {
        super::triggered_event_spawn(world, e);
        return true;
    }
    if index >= harbors {
        return false;
    }
    let d = world.resource::<CargoData>();
    let mut p = d.patrol[d.harbors[index].approach_node + 5];
    let target = d.harbors[index].nodes[0].0;
    p.y = super::water_surface(world, p);
    with_ship(world, e, |_, s| {
        s.pos = p;
        s.rot = movement::look_at(p, target);
    });
    let c = *world.resource::<Convars>();
    if !c.event_enabled || c.event_duration_minutes == 0.0 {
        timer(world, e, Timer::DelayedDestroy, 1.0);
    }
    true
}
