//! The physics world and heightmap as the spawn populations see them (`spawn::SpawnWorld`).

use std::cell::RefCell;

use bevy_ecs::prelude::*;

use crate::entity::Transform;
use crate::entity::spawn::Spawnable;
use crate::math::Vec3;
use crate::physics::Physics;
use crate::spawn::population::Population;
use crate::spawn::siding_pop::Siding;
use crate::spawn::{FillAt, HandlerSettings, Quat, SpawnWorld};
use crate::truth::spawn_points::SpawnPoint;
use crate::vehicle::shore_drift::ShoreMap;
use crate::world::layers::TerrainLayers;

pub struct Env<'a> {
    pub phys: &'a Physics,
    pub layers: &'a TerrainLayers,
    /// The live world (`None`: no brains, no spawn point available).
    pub live: Option<&'a dyn Live>,
}

/// What a fill reads off the live world, between its spawns.
pub trait Live {
    fn brains_in_sphere(&self, pos: Vec3, radius: f32) -> Vec<Option<u32>>;
    fn spawn_point_available(&self, p: &SpawnPoint, prefab: u32, handler_mask: u32) -> bool;
    fn drop_to_ground(&self, pos: &mut Vec3, rot: &mut Quat);
    fn coarse_distance_to_shore(&self, pos: Vec3) -> Option<f32>;
    fn fill_check(&self, w: &dyn SpawnWorld, pop: &Population, handler: &HandlerSettings, at: FillAt);
    fn sidings(&self) -> Vec<Siding>;
    fn siding_point(&self, siding: usize, distance: f32) -> (Vec3, Vec3);
}

impl Live for RefCell<&mut World> {
    fn brains_in_sphere(&self, pos: Vec3, radius: f32) -> Vec<Option<u32>> {
        brains_in_sphere(&mut self.borrow_mut(), pos, radius)
    }

    fn spawn_point_available(&self, p: &SpawnPoint, prefab: u32, handler_mask: u32) -> bool {
        space_checking_available(&self.borrow(), p, prefab, handler_mask)
    }

    fn drop_to_ground(&self, pos: &mut Vec3, rot: &mut Quat) {
        crate::spawn_group::spawn::drop_to_ground(&self.borrow(), pos, rot);
    }

    fn coarse_distance_to_shore(&self, pos: Vec3) -> Option<f32> {
        let world = self.borrow();
        world.get_resource::<ShoreMap>().map(|s| s.0.coarse_distance([pos.x, pos.y, pos.z]))
    }

    fn fill_check(&self, w: &dyn SpawnWorld, pop: &Population, handler: &HandlerSettings, at: FillAt) {
        super::fillcheck::hook(self, w, pop, handler, at);
    }

    fn sidings(&self) -> Vec<Siding> {
        super::sidings::sidings(&mut self.borrow_mut())
    }

    fn siding_point(&self, siding: usize, distance: f32) -> (Vec3, Vec3) {
        super::sidings::point(&self.borrow(), siding, distance)
    }
}

/// port: SpaceCheckingSpawnPoint.IsAvailableTo — the prefab's bounds, scaled, clear at the point's
/// pose. TODO(exact): `spawningActive` (a population's points are no spawn group's).
#[crate::probe::hit]
fn space_checking_available(world: &World, p: &SpawnPoint, prefab: u32, handler_mask: u32) -> bool {
    let Some((custom, mask, scale)) = p.bounds_check else { return true };
    let rot = Quat { x: p.rotation.x, y: p.rotation.y, z: p.rotation.z, w: p.rotation.w };
    let mask = if custom { mask } else { handler_mask as i32 };
    scale == 0.0 || crate::spawn_group::spawn::bounds_free(world, prefab, p.position.into(), rot, scale, mask)
}

/// `GetBrainsInSphere<BaseNPC2>`: every `BaseNPC2` whose position is within `radius` of `pos`,
/// with its `Spawnable.Population` (the brain grid's order doesn't matter to its callers).
pub fn brains_in_sphere(world: &mut World, pos: Vec3, radius: f32) -> Vec<Option<u32>> {
    let all = crate::animal::brain::scan::animals(world);
    let w = &*world;
    all.iter()
        .filter(|&&e| {
            let Some(t) = w.get::<Transform>(e) else { return false };
            let (dx, dy, dz) = (t.position.x - pos.x, t.position.y - pos.y, t.position.z - pos.z);
            dx * dx + dy * dy + dz * dz <= radius * radius
        })
        .map(|&e| w.get::<Spawnable>(e).map(|s| s.population))
        .collect()
}

impl SpawnWorld for Env<'_> {
    fn brains_in_sphere(&self, pos: Vec3, radius: f32) -> Vec<Option<u32>> {
        self.live.map_or_else(Vec::new, |l| l.brains_in_sphere(pos, radius))
    }

    fn spawn_point_available(&self, p: &SpawnPoint, prefab: u32, handler_mask: u32) -> bool {
        self.live.is_some_and(|l| l.spawn_point_available(p, prefab, handler_mask))
    }

    fn drop_to_ground(&self, pos: &mut Vec3, rot: &mut Quat) {
        if let Some(l) = self.live {
            l.drop_to_ground(pos, rot);
        }
    }

    fn coarse_distance_to_shore(&self, pos: Vec3) -> Option<f32> {
        self.live.and_then(|l| l.coarse_distance_to_shore(pos))
    }

    fn fill_check(&self, pop: &Population, handler: &HandlerSettings, at: FillAt) {
        if let Some(l) = self.live {
            l.fill_check(self, pop, handler, at);
        }
    }

    fn sidings(&self) -> Vec<Siding> {
        self.live.map_or_else(Vec::new, |l| l.sidings())
    }

    fn siding_point(&self, siding: usize, distance: f32) -> (Vec3, Vec3) {
        self.live.map_or_else(Default::default, |l| l.siding_point(siding, distance))
    }

    fn vehicle_in_sphere(&self, pos: Vec3, radius: f32) -> bool {
        let filter = rsf_physics::QueryFilter::mask(1 << rsf_physics::layers::layer::VEHICLE_WORLD);
        self.phys.world.check_sphere(pos.into(), radius, &filter)
    }

    fn layers(&self) -> &TerrainLayers {
        self.layers
    }

    fn height(&self, x: f32, z: f32) -> f32 {
        self.phys.world.terrain_height(x, z)
    }

    fn normal(&self, x: f32, z: f32) -> Vec3 {
        self.phys.world.terrain_normal(x, z).into()
    }

    /// port: TerrainHeightMap.GetSlope01(Vector3) — the normal's angle from up over 90°.
    #[crate::probe::hit]
    fn slope01(&self, x: f32, z: f32) -> f32 {
        let n = self.phys.world.terrain_normal(x, z);
        crate::math::unity::angle_v(rsf_physics::v3(0.0, 1.0, 0.0), n) * (1.0 / 90.0)
    }

    // SpawnDistribution.Sample passes no QueryTriggerInteraction (UseGlobal): triggers count.
    fn placement_cast(&self, origin: Vec3, dist: f32, radius: f32, mask: u32) -> Option<(f32, u8)> {
        let filter = rsf_physics::QueryFilter::mask(mask as i32).with_triggers();
        let down = rsf_physics::v3(0.0, -1.0, 0.0);
        let hit = if radius == 0.0 {
            self.phys.world.raycast(origin.into(), down, dist, &filter)
        } else {
            self.phys
                .world
                .spherecast(origin.into(), down, radius, dist, &filter)
        }?;
        Some((hit.point.y, hit.layer))
    }

    fn check_sphere(&self, pos: Vec3, radius: f32, mask: u32) -> bool {
        let filter = rsf_physics::QueryFilter::mask(mask as i32).with_triggers();
        self.phys.world.check_sphere(pos.into(), radius, &filter)
    }
}
