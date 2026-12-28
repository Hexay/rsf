//! `BasePlayer.GetWaterFactors`: how much of a player's collider is under water, waves, pools and
//! `WaterVisibilityTrigger`s (labs, tunnels) included, through `water_level_port`.
//! TODO(exact): the deep sea's waves (`GetOceanSimulation(isDeep)`); a mount's
//! `WaterFactorForPlayer`; the cargo ship's own `WaterVisibilityTrigger` for a player it doesn't parent.

use bevy_ecs::prelude::*;
use rsf_physics::layers::layer;
use rsf_physics::terrain::deep_sea;
use rsf_physics::vanilla::{Bounds, rotate_managed};
use rsf_physics::{Obb, Quat, QueryFilter, Vec3, Volume};

use super::ocean_waves::Waves;
use super::water_level_port::{WaterInfo, WaterQueries, factor_along, get_water_info_along};
use super::water_points::{self, WaterPoint};
use super::water_volumes;
use crate::entity::Transform;
use crate::entity::colliders::PlayerShape;
use crate::entity::player::{Player, flags};
use crate::physics::Physics;

/// `WaterCollision.GetIgnore(Vector3)`'s default radius.
const IGNORE_RADIUS: f32 = 0.01;

/// `WaterCollision.GetIgnore(pos)` over the map's volumes.
pub fn ignored_at(phys: &Physics, pos: Vec3) -> bool {
    phys.world.water_ignored(&Volume::Sphere { center: pos, radius: IGNORE_RADIUS })
}

/// The water lookups at one player's capsule, or a point's sphere.
struct PlayerWater<'a> {
    world: &'a World,
    phys: &'a Physics,
    capsule: Volume,
}

impl PlayerWater<'_> {
    fn point(&self, pos: Vec3) -> WaterPoint {
        water_points::sample(self.world, &[pos], Waves::Update)[0]
    }

    /// The first of the player's `triggers` that is a `WaterVolume` passing `test`.
    /// TODO(exact): `triggers` holds what the last physics step entered, in enter order; ours is the
    /// overlap now, in net id order.
    fn volumes(&self, test: impl Fn(&water_volumes::Volume) -> Option<WaterInfo>) -> WaterInfo {
        let mut refs = Vec::new();
        self.phys.world.trigger_overlap(&self.capsule, &QueryFilter::mask(1 << layer::TRIGGER).with_triggers(), &mut refs);
        let mut owners: Vec<u64> = refs.into_iter().filter_map(|r| Some(self.phys.world.describe(r)?.1)).filter(|&o| o != 0).collect();
        owners.sort_unstable();
        owners.dedup();
        let live = |o| water_volumes::live(self.world, crate::building::vis::entity_of(self.world, o)?);
        owners.into_iter().filter_map(live).find_map(|v| test(&v)).unwrap_or_default()
    }
}

impl WaterQueries for PlayerWater<'_> {
    fn water_level(&self, pos: Vec3, waves: bool) -> f32 {
        debug_assert!(waves, "GetWaterFactors passes waves: true");
        self.point(pos).water
    }

    fn terrain_height(&self, pos: Vec3) -> Option<f32> {
        super::terrain_meta_maps::height_map(self.world).map(|h| h.height(pos.x, pos.z))
    }

    fn volumes_at(&self, pos: Vec3, _: Option<u64>) -> WaterInfo {
        self.volumes(|v| water_volumes::test_at(v, pos))
    }

    fn volumes_in(&self, bounds: &Bounds, _: Option<u64>) -> WaterInfo {
        self.volumes(|v| water_volumes::test_in(v, bounds))
    }

    fn volumes_along(&self, start: Vec3, end: Vec3, radius: f32, _: Option<u64>) -> WaterInfo {
        self.volumes(|v| water_volumes::test_along(v, start, end, radius))
    }

    fn ignore_at(&self, pos: Vec3) -> bool {
        ignored_at(self.phys, pos)
    }

    fn ignore_in(&self, b: &Bounds) -> bool {
        self.phys.world.water_ignored(&Volume::Box(Obb { center: b.center, rotation: Quat::IDENTITY, half: b.extents }))
    }

    fn ignore_along(&self, start: Vec3, end: Vec3, radius: f32) -> bool {
        self.phys.world.water_ignored(&Volume::Capsule { a: start, b: end, radius })
    }
}

/// `GetWaterInfoFromVolumes`' `Vis.Components` radius without an entity.
const POINT_RADIUS: f32 = 0.1;

/// port: WaterLevel.GetWaterOrTerrainSurface — waves and volumes, for no entity.
#[crate::probe::hit]
pub fn water_or_terrain_surface(world: &World, pos: Vec3) -> f32 {
    let q = PlayerWater { world, phys: world.resource::<Physics>(), capsule: Volume::Sphere { center: pos, radius: POINT_RADIUS } };
    let info = super::water_level_port::get_water_info(&q, pos, true, true, None);
    rsf_unity::mathf::max(info.surface_level, info.terrain_height)
}

/// `GetParentEntity().BlocksWaterFor(player)`:a cargo ship always; a submarine only a rider it seats.
fn parent_blocks(world: &World, player: Entity) -> bool {
    crate::children::parent_of(world, player).is_some_and(|p| crate::deployable::ctx::is(world, p, "CargoShip"))
}

/// port: BasePlayerJobs.GetWaterFactorsParamsJobIndirect.Execute — the collider's sphere centres
/// where `pos` and `rot` put it.
#[crate::probe::hit]
fn capsule(shape: PlayerShape, pos: Vec3, rot: Quat) -> (Vec3, Vec3) {
    let (center, half) = (Vec3::UP * shape.center(), shape.height() * 0.5 - shape.radius());
    (pos + rotate_managed(rot, center - Vec3::UP * half), pos + rotate_managed(rot, center + Vec3::UP * half))
}

/// `BasePlayer.GetWaterFactors` for one unmounted player at world `pos`; None in the deep sea,
/// whose waves ours doesn't know. No port tag until the module's TODO(exact)s are resolved.
pub fn factor(world: &mut World, player: Entity, pos: Vec3) -> Option<f32> {
    if parent_blocks(world, player) {
        return Some(0.0);
    }
    if deep_sea::contains(pos.x, pos.y, pos.z) {
        return None;
    }
    crate::truth::bones::tree(world);
    let shape = PlayerShape::current(world, player);
    along(world, capsule(shape, pos, rotation(world, player)), shape.radius())
}

/// port: BasePlayer.GetUnmountedWaterFactor — the collider where the player stands now, a sleeper's a
/// sphere. None in the deep sea or without physics. Pools count once a [`factor`] has loaded the bones.
#[crate::probe::hit]
pub fn unmounted(world: &World, player: Entity) -> Option<f32> {
    if parent_blocks(world, player) {
        return Some(0.0);
    }
    let pos: Vec3 = world.get::<Transform>(player)?.position.into();
    if deep_sea::contains(pos.x, pos.y, pos.z) {
        return None;
    }
    let (shape, rot) = (PlayerShape::current(world, player), rotation(world, player));
    let sleeping = world.get::<Player>(player).is_some_and(|p| p.has(flags::SLEEPING));
    let half = if shape.height() <= 2.0 * shape.radius() || sleeping { 0.0 } else { shape.height() * 0.5 - shape.radius() };
    let (at, up) = (pos + rotate_managed(rot, Vec3::UP * shape.center()), rotate_managed(rot, Vec3::UP));
    along(world, (at - up * half, at + up * half), shape.radius())
}

/// `playerCollider.transform.rotation`: a parented player's is its parent's.
fn rotation(world: &World, player: Entity) -> Quat {
    crate::parent::of(world, player).map_or(Quat::IDENTITY, |p| crate::parent::frame(world, p.entity).1)
}

fn along(world: &World, (start, end): (Vec3, Vec3), radius: f32) -> Option<f32> {
    let phys = world.get_resource::<Physics>()?;
    let q = PlayerWater { world, phys, capsule: Volume::Capsule { a: start, b: end, radius } };
    let info = get_water_info_along(&q, start, end, radius, true, true, None);
    Some(factor_along(&info, start, end, radius))
}
