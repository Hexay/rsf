//! The map's `TerrainCollisionTrigger` volumes (cave and tunnel entrances): triggers, so no query
//! sees them; `TerrainCollision.GetIgnore` and a rigidbody's `IgnoreCollision` with the terrain
//! while it is inside one do. The `WaterVisibilityTrigger`s (`library::water_ignores`) use the same set.

use crate::bvh::Bvh;
use crate::math::{Aabb, Vec3};
use crate::shape::{Collider, Volume};

pub(super) struct TerrainIgnores {
    volumes: Vec<Collider>,
    bvh: Bvh,
}

impl TerrainIgnores {
    pub(super) fn new(volumes: Vec<Collider>) -> TerrainIgnores {
        let boxes: Vec<Aabb> = volumes.iter().map(|c| c.geom.aabb()).collect();
        TerrainIgnores { bvh: Bvh::build(&boxes, 0.0), volumes }
    }

    pub(super) fn len(&self) -> usize {
        self.volumes.len()
    }

    /// Whether the sphere touches a volume (`GamePhysics.CheckSphere<TerrainCollisionTrigger>`).
    pub(super) fn touches(&self, center: Vec3, radius: f32) -> bool {
        self.overlaps(&Volume::Sphere { center, radius })
    }

    pub(super) fn overlaps(&self, volume: &Volume) -> bool {
        if self.volumes.is_empty() {
            return false;
        }
        let mut hit = false;
        self.bvh.query(&volume.aabb(), |i| {
            hit = hit || self.volumes[i as usize].geom.overlaps(volume);
        });
        hit
    }
}

impl super::PhysicsWorld {
    /// Sets the map placements' `WaterVisibilityTrigger` volumes.
    pub fn set_water_ignores(&mut self, volumes: Vec<Collider>) {
        self.water_ignores = TerrainIgnores::new(volumes);
    }

    pub fn water_ignore_count(&self) -> usize {
        self.water_ignores.len()
    }

    /// `WaterCollision.GetIgnore` over the map's volumes (an entity's move with it: the caller's).
    pub fn water_ignored(&self, volume: &Volume) -> bool {
        self.water_ignores.overlaps(volume)
    }
}
