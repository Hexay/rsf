//! The physics world and heightmap as the spawn populations see them (`spawn::SpawnWorld`).

use bevy_ecs::prelude::*;

use crate::entity::Transform;
use crate::entity::spawn::Spawnable;
use crate::math::Vec3;
use crate::physics::Physics;
use crate::spawn::SpawnWorld;
use crate::world::layers::TerrainLayers;

pub struct Env<'a> {
    pub phys: &'a Physics,
    pub layers: &'a TerrainLayers,
    /// The live world's [`brains_in_sphere`] (`None`: no brains).
    pub brains: Option<&'a dyn Fn(Vec3, f32) -> Vec<Option<u32>>>,
}

/// `GetBrainsInSphere<BaseNPC2>`: every `BaseNPC2` whose position is within `radius` of `pos`,
/// with its `Spawnable.Population` (the brain grid's order doesn't matter to its callers).
pub fn brains_in_sphere(world: &mut World, pos: Vec3, radius: f32) -> Vec<Option<u32>> {
    let mut q = world.query::<(Entity, &Transform, Option<&Spawnable>)>();
    let w = &*world;
    q.iter(w)
        .filter(|(e, t, _)| {
            let (dx, dy, dz) = (t.position.x - pos.x, t.position.y - pos.y, t.position.z - pos.z);
            dx * dx + dy * dy + dz * dz <= radius * radius && crate::deployable::ctx::is(w, *e, "BaseNPC2")
        })
        .map(|(_, _, s)| s.map(|s| s.population))
        .collect()
}

impl SpawnWorld for Env<'_> {
    fn brains_in_sphere(&self, pos: Vec3, radius: f32) -> Vec<Option<u32>> {
        self.brains.map_or_else(Vec::new, |f| f(pos, radius))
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
        n.y.clamp(-1.0, 1.0).acos().to_degrees() / 90.0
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
