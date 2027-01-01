//! Every socketed entity in the cells its bounds reach, built once while a save's links are made: looking at all of
//! them for each of them took minutes for a world of 20,000 building parts.

use std::collections::{HashMap, HashSet};

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::links::{Links, sphere_of};
use crate::math::cast::f32_i32;

const CELL: f32 = 16.0;
/// Over the rounding of a distance at the map's edge.
const MARGIN: f32 = 0.1;

pub struct Near(HashMap<[i32; 3], Vec<Entity>>);

fn cells(centre: Vec3, radius: f32) -> impl Iterator<Item = [i32; 3]> {
    let span = |c: f32| f32_i32(((c - radius - MARGIN) / CELL).floor())..=f32_i32(((c + radius + MARGIN) / CELL).floor());
    let (ys, zs) = (span(centre.y), span(centre.z));
    span(centre.x).flat_map(move |x| {
        let zs = zs.clone();
        ys.clone().flat_map(move |y| zs.clone().map(move |z| [x, y, z]))
    })
}

impl Near {
    pub fn of(world: &mut World) -> Near {
        let all: Vec<Entity> = world.query_filtered::<Entity, With<Links>>().iter(world).collect();
        let mut map = HashMap::<_, Vec<_>>::new();
        for e in all {
            let (centre, radius) = sphere_of(world, e);
            for c in cells(centre, radius) {
                map.entry(c).or_default().push(e);
            }
        }
        Near(map)
    }

    /// Everything whose bounds may touch the sphere, and some beyond.
    pub fn around(&self, centre: Vec3, radius: f32) -> HashSet<Entity> {
        cells(centre, radius).filter_map(|c| self.0.get(&c)).flatten().copied().collect()
    }
}
