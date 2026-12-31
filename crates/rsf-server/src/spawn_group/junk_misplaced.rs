//! A pile gone in its own `Spawn`: a floating one beside a large vehicle or in a monument, a dive site under a large
//! vehicle or in a boat station's build area.

use bevy_ecs::prelude::*;
use rsf_physics::vanilla::Obb;
use rsf_physics::{Vec3, layers, v3};

use super::junk_sink::{self, pile};
use crate::deployable::boat_station::{build_area_obb, is_station};
use crate::deployable::small::boat_station_port::{BoatStations, get_station_intersecting_obb};
use crate::deployable::small::junk_port::{self, JunkEffect, JunkKind};
use crate::entity::{Networkable, bounds};
use crate::physics::game_overloads_port::check_sphere_realm;
use crate::physics::game_port::TriggerInteraction;
use crate::truth::Prefabs;
use crate::world::layers::TerrainLayers;

/// `JunkPileWater.VehicleCheckRadius` of every junkpile_water prefab (entities.json), and `DiveSite.Spawn`'s.
const VEHICLE_RADIUS: f32 = 5.0;

/// port: JunkPileWater.Spawn — after `base.Spawn`; its move to the surface: `junk::spawn_position`.
/// port: DiveSite.Spawn
#[crate::probe::hit]
pub fn kill_misplaced(world: &mut World, e: Entity) {
    let Some((_, _, kind, at)) = pile(world, e) else { return };
    let at = v3(at.x, at.y, at.z);
    let sea = v3(at.x, 0.0, at.z);
    let effect = match kind {
        JunkKind::JunkPileWater if vehicle_near(world, at) => Some(JunkEffect::Kill),
        JunkKind::JunkPileWater => {
            let topology = world.get_resource::<TerrainLayers>().map(|l| l.topology.topology(l.normalize(at.x), l.normalize(at.z)));
            junk_port::kill_if_in_monument(topology, true)
        }
        JunkKind::DiveSite => junk_port::dive_site_spawn(at, vehicle_near(world, sea), in_boat_station(world, e, sea)),
        _ => None,
    };
    junk_sink::apply(world, e, effect.into_iter().collect());
}

fn vehicle_near(world: &World, at: Vec3) -> bool {
    check_sphere_realm(world, at, VEHICLE_RADIUS, 1 << layers::layer::VEHICLE_LARGE, TriggerInteraction::UseGlobal)
}

/// `BoatBuildingStation.GetStationIntersectingOBB(new OBB(at, lossyScale, rotation, bounds)) != null`.
fn in_boat_station(world: &mut World, e: Entity, at: Vec3) -> bool {
    let Some(b) = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).and_then(|p| p.bounds) else { return false };
    let site = Obb::new(at, bounds::scale_of(world, e), bounds::world_frame(world, e).1, b);
    let all: Vec<Entity> = world.query_filtered::<Entity, With<Networkable>>().iter(world).collect();
    let mut stations = BoatStations::default();
    let mut areas = Vec::new();
    for s in all.into_iter().filter(|&s| is_station(world, s)) {
        let p = bounds::world_frame(world, s).0;
        stations.server_stations.add(s.to_bits(), p.x, p.z);
        areas.extend(build_area_obb(world, s, 0.0).map(|a| (s.to_bits(), a)));
    }
    let intersects = |s: u64| areas.iter().any(|(id, a)| *id == s && a.intersects(&site));
    get_station_intersecting_obb(&stations, site.position, site.extents, intersects).is_some()
}
