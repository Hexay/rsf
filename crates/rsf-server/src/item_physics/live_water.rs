//! `WaterLevel.GetWaterInfo` in the running world ([`WaterQueries`]): the water map and the mainland
//! ocean's waves (`world::water_points`), then the placed `WaterVolume`s, but for the map's
//! `WaterVisibilityTrigger`s. TODO(exact): the deep sea's own ocean simulation; an entity's `triggers`
//! are the volumes its colliders touch now, not what the last physics step entered.

use bevy_ecs::prelude::*;
use rsf_physics::vanilla::Bounds;
use rsf_physics::{Obb, Quat, Vec3, Volume};

use crate::physics::Physics;
use crate::world::ocean_waves::Waves;
use crate::world::player_water::{POINT_RADIUS, ignored_at};
use crate::world::terrain_meta_maps::height_map;
use crate::world::water_level_port::{WaterInfo, WaterQueries, get_water_info, get_water_info_bounds};
use crate::world::{water_points, water_volumes};

struct LiveWater<'w> {
    world: &'w World,
    reader: Waves,
}

/// port: WaterLevel.Test(Vector3,bool,bool,BaseEntity) — with waves and volumes, for `e`. Pools count once
/// `bones::tree` is loaded.
#[crate::probe::hit]
pub fn test(world: &World, e: Entity, pos: Vec3) -> bool {
    let id = world.get::<crate::entity::Networkable>(e).map(|n| n.id.0);
    test_for(world, id, pos)
}

/// [`test`] for the entity of net id `id`.
pub fn test_for(world: &World, id: Option<u64>, pos: Vec3) -> bool {
    get_water_info(&LiveWater { world, reader: Waves::now(world) }, pos, true, true, id).is_valid
}

/// `WaterLevel.GetWaterInfo(pos, waves, volumes)` in `ServerMgr.Update`.
pub fn water_info(world: &mut World, pos: Vec3, waves: bool, volumes: bool) -> WaterInfo {
    water_info_for(world, pos, waves, volumes, Waves::Update)
}

/// `WaterLevel.GetWaterInfo(bounds, waves: true, volumes: true)` in a fixed step.
pub fn water_info_in(world: &mut World, bounds: &Bounds) -> WaterInfo {
    crate::truth::bones::tree(world);
    get_water_info_bounds(&LiveWater { world, reader: Waves::FixedStep }, bounds, true, true, None)
}

/// `WaterLevel.GetWaterInfo(pos, waves, volumes)` as `reader` sees the waves.
pub fn water_info_for(world: &mut World, pos: Vec3, waves: bool, volumes: bool, reader: Waves) -> WaterInfo {
    if volumes {
        crate::truth::bones::tree(world);
    }
    get_water_info(&LiveWater { world, reader }, pos, waves, volumes, None)
}

/// `WaterLevel.Test(pos, waves: false, volumes: false)`.
pub fn under_still_water(world: &World, pos: Vec3) -> bool {
    get_water_info(&LiveWater { world, reader: Waves::Update }, pos, false, false, None).is_valid
}

fn aabb(b: &Bounds) -> Volume {
    Volume::Box(Obb { center: b.center, rotation: Quat::IDENTITY, half: b.extents })
}

impl LiveWater<'_> {
    fn volumes(&self, reach: &Volume, id: Option<u64>, test: impl Fn(&water_volumes::Volume) -> Option<WaterInfo>) -> WaterInfo {
        let phys = self.world.get_resource::<Physics>();
        phys.and_then(|p| water_volumes::touched(self.world, p, reach, id, test)).unwrap_or_default()
    }
}

impl WaterQueries for LiveWater<'_> {
    fn water_level(&self, pos: Vec3, waves: bool) -> f32 {
        water_points::level(self.world, pos, waves.then_some(self.reader))
    }

    fn terrain_height(&self, pos: Vec3) -> Option<f32> {
        height_map(self.world).map(|h| h.height(pos.x, pos.z))
    }

    fn volumes_at(&self, pos: Vec3, id: Option<u64>) -> WaterInfo {
        self.volumes(&Volume::Sphere { center: pos, radius: POINT_RADIUS }, id, |v| water_volumes::test_at(v, pos))
    }

    fn volumes_in(&self, b: &Bounds, id: Option<u64>) -> WaterInfo {
        self.volumes(&aabb(b), id, |v| water_volumes::test_in(v, b))
    }

    fn volumes_along(&self, start: Vec3, end: Vec3, radius: f32, id: Option<u64>) -> WaterInfo {
        self.volumes(&Volume::Capsule { a: start, b: end, radius }, id, |v| water_volumes::test_along(v, start, end, radius))
    }

    fn ignore_at(&self, pos: Vec3) -> bool {
        self.world.get_resource::<Physics>().is_some_and(|p| ignored_at(p, pos))
    }

    fn ignore_in(&self, b: &Bounds) -> bool {
        self.world.get_resource::<Physics>().is_some_and(|p| p.world.water_ignored(&aabb(b)))
    }

    fn ignore_along(&self, a: Vec3, b: Vec3, radius: f32) -> bool {
        self.world.get_resource::<Physics>().is_some_and(|p| p.world.water_ignored(&Volume::Capsule { a, b, radius }))
    }
}
