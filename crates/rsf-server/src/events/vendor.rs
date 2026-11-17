//! The travelling vendor's event gate (docs/server/EVENTS.md § Travelling vendor): the vendor
//! drives the ring road, a main road (`hierarchy` 0) whose ends meet; procedural maps under the
//! ring's `MinWorldSize` have none (1000/12345 and 2000/2026: side and trail roads only), so
//! vanilla never spawns one there. The vehicle itself is not ported.

use bevy_ecs::prelude::*;

use crate::math::unity::eq_v;
use rsf_physics::v3;

fn convar_on(world: &World, name: &str) -> bool {
    let v = world.get_resource::<crate::conn::convars::ConsoleVars>().and_then(|v| v.get(name));
    v.is_none_or(|v| v.eq_ignore_ascii_case("true") || v == "1")
}

/// `TerrainMeta.Path.MainRoads`: the `.map` roads of hierarchy 0 (`TerrainPath.AddRoad`).
fn main_roads(world: &World) -> Vec<Vec<rsf_physics::Vec3>> {
    let Some(info) = world.get_resource::<crate::world::WorldInfo>() else { return Vec::new() };
    info.paths
        .iter()
        .filter(|p| p.name.as_deref().is_some_and(|n| n.contains("Road")) && p.hierarchy == 0)
        .map(|p| p.nodes.iter().map(|n| v3(n.x, n.y, n.z)).collect())
        .collect()
}

/// port: TravellingVendorEvent.RunEvent — no vendor alive, roads, `travellingvendor.should_spawn`,
/// no road Bradley (`RoadBradleys.StaticBradleyCount`) and a main road, then
/// `SpawnTravellingVendorForEvent`.
#[crate::probe::hit]
pub fn run_event(world: &mut World) {
    let roads = super::bradley::road::roads(world);
    let bradleys = world.get_resource::<super::bradley::road::RoadBradleys>().map_or(0, |r| r.0.len());
    if roads.is_empty() || !convar_on(world, "travellingvendor.should_spawn") || bradleys > 0 || main_roads(world).is_empty() {
        return;
    }
    if spawn_for_event(world).is_none() {
        tracing::info!("Failed to spawn travelling vendor.");
    }
}

/// port: TravellingVendor.SpawnTravellingVendorForEvent — up to the ring road's lookup; a world
/// with one is not ported (its interest-node and spawn-point draws would follow).
#[crate::probe::hit]
fn spawn_for_event(world: &mut World) -> Option<Entity> {
    let mains = main_roads(world);
    if mains.is_empty() {
        tracing::info!("Can't spawn Travelling Vendor: No roads available to spawn on.");
        return None;
    }
    let Some(ring) = mains.iter().find(|r| r.first().zip(r.last()).is_some_and(|(a, b)| eq_v(*a, *b))) else {
        tracing::info!("Can't spawn Travelling Vendor: can't find Ring Road.");
        return None;
    };
    if ring.is_empty() {
        tracing::info!("Can't spawn Travelling Vendor: Road has no points.");
        return None;
    }
    tracing::warn!("travelling vendor: ring road of {} points, the vendor is not ported", ring.len());
    None
}

/// port: TravellingVendor.svspawntravellingvendorevent — `travellingvendor.startevent`.
#[crate::probe::hit]
pub fn start_event_command(world: &mut World, _arg: &crate::console::Arg) -> String {
    match spawn_for_event(world) {
        Some(_) => "Spawned Travelling Vendor.".into(),
        None => "Failed to spawn Travelling Vendor.".into(),
    }
}
