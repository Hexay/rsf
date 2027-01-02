//! The harbor visit: approach (the harbor's `BasePath` nodes at their `maxVelocityOnApproach`),
//! docking (flags, the leave timers, a loot refresh), leaving, the approach's end; the horn.
//! The cranes: `crane`. Not ported: `HarborProximityManager`.

use bevy_ecs::prelude::*;
use rsf_plugins::Hook;
use rsf_proto::generated::protobuf::{OceanPaths, VectorList};
use rsf_proto::generated::unityengine::Vector3;
use rsf_unity::arr::arr;
use rsf_vehicle::cargo_ship_port::cargo_approach_path;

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
    clear_all_harbor_entities_on_ship(world, e);
    let nodes = &world.resource::<CargoData>().harbors[s.harbor_index as usize].nodes;
    let middle = nodes[nodes.len() / 2].0;
    super::crane::replenish_near(world, middle);
}

/// port: CargoShip.ClearAllHarborEntitiesOnShip — the containers parented to it killed.
#[crate::probe::hit]
fn clear_all_harbor_entities_on_ship(world: &mut World, e: Entity) {
    let kids: Vec<Entity> = world
        .iter_entities()
        .map(|c| c.id())
        .filter(|&c| world.get::<super::crane::Container>(c).is_some() && crate::children::parent_of(world, c) == Some(e))
        .collect();
    for c in kids {
        crate::entity::kill::kill(world, c);
    }
}

/// OnArrivedAtHarbor's crane loop: each crane whose bounds come within 150 m gets the ship's destinations in its
/// reach, the first after `delay`, each next one `dock_time × [0.1, 0.15)` later.
fn assign_cranes(world: &mut World, e: Entity, s: &CargoShip, mut delay: f32, dock_time: f32) {
    let frame = [crate::math::unity::transform::local(s.pos, s.rot)];
    let dests: Vec<(rsf_physics::Vec3, rsf_physics::Quat)> = world
        .resource::<super::crane::data::CraneData>()
        .destinations
        .iter()
        .filter(|(layout, _)| *layout < 0 || *layout == s.layout as i32)
        .map(|(_, chain)| {
            let c: Vec<_> = frame.iter().chain(chain).copied().collect();
            (crate::math::unity::transform::world_position(&c), crate::math::unity::transform::world_rotation(&c))
        })
        .collect();
    for crane in super::crane::all(world) {
        let p = crate::entity::bounds::closest_point(world, crane, s.pos);
        if crate::math::unity::sqr_magnitude(p - s.pos) > 22500.0 {
            continue;
        }
        let mine: Vec<_> = dests.iter().copied().filter(|(d, _)| super::crane::is_destination_valid(world, crane, *d)).collect();
        if !mine.is_empty() {
            super::crane::assign_destination(world, crane, &mine, e, delay);
            let r = crate::rand::range(world, "CargoShip.OnArrivedAtHarbor", 0.1, 0.15);
            delay = (f64::from(delay) + f64::from(dock_time) * f64::from(r)) as f32;
        }
    }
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

/// port: CargoShip.OnArrivedAtHarbor — docked; the cranes' destinations (`assign_cranes`), the
/// leave timers, a loot round, the harbor flag.
#[crate::probe::hit]
fn on_arrived_at_harbor(world: &mut World, e: Entity, s: &mut CargoShip) {
    let c = *world.resource::<Convars>();
    flags::set(world, e, RESERVED1, true);
    let k = |f: f32| (f64::from(c.dock_time) * f64::from(f)) as f32;
    let delay = crate::rand::range(world, "CargoShip.OnArrivedAtHarbor", k(0.05), k(0.1));
    assign_cranes(world, e, s, delay, c.dock_time);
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

/// `CalculateHarborApproachNodes`' LineOfSightRadius mask (Default, Terrain, World, Vehicle Large…).
const APPROACH_MASK: i32 = 1_084_293_377;

/// port: CargoShip.CalculateHarborApproachNodes — once: per harbor, the OceanPatrolFar node
/// nearest its first node, 20× farther without a 3 m-radius line of sight 3 m up. Without the
/// physics scene the dumped node stays.
#[crate::probe::hit]
pub fn calculate_harbor_approach_nodes(world: &mut World) {
    if world.resource::<CargoData>().approaches_calculated {
        return;
    }
    world.resource_mut::<CargoData>().approaches_calculated = true;
    let Some(physics) = world.get_resource::<crate::physics::Physics>() else { return };
    let d = world.resource::<CargoData>();
    let picks = approach_nodes(physics, &d.patrol, &d.harbors);
    let mut d = world.resource_mut::<CargoData>();
    for (h, j) in d.harbors.iter_mut().zip(picks) {
        if h.approach_node != j {
            tracing::warn!("cargo: harbor approach node {j}, at start {}", h.approach_node);
        }
        h.approach_node = j;
    }
}

/// Each harbor's approach node; the list ends at the first harbor without one.
pub fn approach_nodes(physics: &crate::physics::Physics, patrol: &[rsf_physics::Vec3], harbors: &[super::data::Harbor]) -> Vec<usize> {
    let game = physics.game();
    let up = rsf_physics::v3(0.0, 3.0, 0.0);
    let mut picks = Vec::with_capacity(harbors.len());
    for h in harbors {
        let position = h.nodes[0].0;
        let mut best = (f32::MAX, None);
        for (j, &v) in patrol.iter().enumerate() {
            let mut cost = crate::stability::socket::distance(v, position);
            if !game.line_of_sight_radius(v + up, position + up, APPROACH_MASK, 3.0, 0.0, 0.0, None) {
                cost *= 20.0;
            }
            if cost < best.0 {
                best = (cost, Some(j));
            }
        }
        let Some(j) = best.1 else {
            tracing::warn!("Cargo couldn't find harbor approach node. Are you sure ocean paths have been generated?");
            break;
        };
        picks.push(j);
    }
    picks
}

/// `BasePlayer.SendCargoPatrolPath`'s `cachedOceanPaths`: the patrol path and each harbor's
/// approach path. `None` without a dumped patrol path.
pub fn ocean_paths(world: &mut World) -> Option<OceanPaths> {
    world.get_resource::<CargoData>().filter(|d| !d.patrol.is_empty())?;
    calculate_harbor_approach_nodes(world);
    let d = world.resource::<CargoData>();
    let total = d.harbors.len() as i32;
    let proto = |[x, y, z]: [f32; 3]| Vector3 { x, y, z };
    let approach = |i: i32| {
        let h = &d.harbors[i as usize];
        cargo_approach_path(i, total, &mut |_| arr(d.patrol[h.approach_node]), &mut |_| h.nodes.iter().map(|n| arr(n.0)).collect())
    };
    Some(OceanPaths {
        cargo_patrol_path: d.patrol.iter().map(|&p| proto(arr(p))).collect(),
        harbor_approaches: (0..total).filter_map(approach).map(|l| VectorList { vector_points: l.into_iter().map(proto).collect() }).collect(),
    })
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
