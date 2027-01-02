//! The live world's side of the rail population (`spawn::siding_pop`): its prefabs' `TrainCar`s, and
//! `TrainTrackSpline.SidingSplines` with the engines on them.

use bevy_ecs::prelude::*;

use super::Spawner;
use crate::entity::Networkable;
use crate::math::Vec3;
use crate::spawn::SpawnHandler;
use crate::spawn::siding_pop::{Car, Siding};
use crate::spawn_group::group_port::rail_prefab_weight;
use crate::truth::Prefabs;
use crate::truth::trains::TrainTracks;
use crate::vehicle::engine::{train_signal::TrackUser, train_track};

const WAGONS_PER_ENGINE: &str = "traincar.wagons_per_engine";

/// The rail population's cars, and its weights by the convar.
pub(super) fn initialize(world: &World, handler: &mut SpawnHandler) {
    let prefabs = world.resource::<Prefabs>();
    for p in handler.populations.iter_mut().filter(|p| p.def.is_rail()) {
        let car = |id: u32| {
            let info = prefabs.get(id).filter(|i| i.is("TrainCar"))?;
            let half = info.bounds.map_or(rsf_physics::Vec3::ZERO, |b| b.extents);
            Some(Car { engine: info.is("TrainEngine"), radius: half.x.max(half.y).max(half.z) })
        };
        p.cars = p.prefabs.iter().map(|e| car(e.id)).collect();
    }
    let vars = world.get_resource::<crate::conn::convars::ConsoleVars>();
    weigh(handler, vars.and_then(|v| v.get(WAGONS_PER_ENGINE)?.parse().ok()).unwrap_or(2));
}

fn weigh(handler: &mut SpawnHandler, wagons_per_engine: i32) {
    for p in handler.populations.iter_mut().filter(|p| p.def.is_rail()) {
        for (e, car) in p.prefabs.iter_mut().zip(&p.cars) {
            let count = p.def.prefab_weights.get(&e.path).and_then(|w| w.0);
            e.weight = rail_prefab_weight(count, car.map(|c| !c.engine), wagons_per_engine);
        }
    }
}

/// `traincar.wagons_per_engine` set at runtime: vanilla's fills read it live. true = `name` is it.
pub fn set_wagons_per_engine(world: &mut World, name: &str, value: &str) -> bool {
    if name != WAGONS_PER_ENGINE {
        return false;
    }
    if let (Ok(n), Some(mut s)) = (value.parse(), world.get_resource_mut::<Spawner>()) {
        weigh(&mut s.handler, n);
    }
    true
}

pub(super) fn sidings(world: &mut World) -> Vec<Siding> {
    if world.get_resource::<TrainTracks>().is_none_or(|t| t.sidings.is_empty()) {
        return Vec::new();
    }
    let mut users = world.query::<(&TrackUser, &Networkable)>();
    let prefabs = world.resource::<Prefabs>();
    let engine = |n: &Networkable| prefabs.get(n.prefab_id).is_some_and(|i| i.is("TrainEngine"));
    let engines: Vec<usize> = users.iter(world).filter(|(_, n)| engine(n)).map(|(u, _)| u.spline).collect();
    let t = world.resource::<TrainTracks>();
    t.sidings.iter().map(|s| Siding { length: t.datas[t.splines[*s].data].length, has_engine: engines.contains(s) }).collect()
}

/// `GetPointAndTangentCubicHermiteWorld` on a siding.
pub(super) fn point(world: &World, siding: usize, distance: f32) -> (Vec3, Vec3) {
    let t = world.resource::<TrainTracks>();
    let (p, tangent) = train_track::point_and_tangent_world(t, t.sidings[siding], distance);
    (p.into(), tangent.into())
}
