//! One shark's reach into the world (`rsf_ai`'s `SharkEnv`).

use bevy_ecs::prelude::*;
use rsf_ai::animal::shark::{CastHit, SharkConvars, SharkEnv};
use rsf_ai::animal::shark_motion::{direction, distance};
use rsf_ai::math::V3;
use rsf_physics::{QueryFilter, Vec3 as PVec3, v3};

use crate::deployable::ctx;
use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex, Transform, bounds};
use crate::math::unity;

/// `ValidTarget`'s sight mask.
const SIGHT: i32 = 10_551_552;

pub(super) struct Host<'w> {
    pub world: &'w mut World,
    pub e: Entity,
}

fn p3(p: V3) -> PVec3 {
    v3(p[0], p[1], p[2])
}

fn arr(p: PVec3) -> V3 {
    [p.x, p.y, p.z]
}

impl Host<'_> {
    fn player(&self, id: u64) -> Option<Entity> {
        let e = *self.world.get_resource::<NetIndex>()?.0.get(&NetId(id))?;
        self.world.get::<Player>(e).map(|_| e)
    }

    /// An unmounted player is in the water; a rider only of a float in use.
    fn swims(&mut self, player: Entity) -> bool {
        if crate::entity::player_flags::get_mounted(self.world, player).is_some() {
            // TODO(exact): a WaterInflatable whose buoyancy is off isn't a target either
            return crate::entity::player_flags::get_mounted_vehicle(self.world, player).is_none();
        }
        let at = bounds::center_point(self.world, player);
        crate::item_physics::live_water::water_info(self.world, at, true, false).is_valid
    }
}

impl SharkEnv for Host<'_> {
    // TODO(exact): shark.forceSurfaceAmount and shark.disable
    fn convars(&self) -> SharkConvars {
        SharkConvars::default()
    }
    fn is_server(&self) -> bool {
        true
    }
    fn realtime(&self) -> f32 {
        crate::sim::realtime(self.world)
    }
    fn delta_time(&self) -> f32 {
        crate::determinism::start::delta(self.world)
    }
    fn position(&mut self) -> V3 {
        self.world.get::<Transform>(self.e).map_or([0.0; 3], |t| [t.position.x, t.position.y, t.position.z])
    }
    fn set_position(&mut self, p: V3) {
        crate::animal::swim_tick::store_pose(self.world, self.e, p3(p), None);
    }
    fn rotation(&mut self) -> [f32; 4] {
        let q = bounds::transform_rotation(self.world, self.e);
        [q.x, q.y, q.z, q.w]
    }
    fn set_rotation(&mut self, q: [f32; 4]) {
        let at = p3(self.position());
        let q = unity::transform::store(rsf_physics::Quat { x: q[0], y: q[1], z: q[2], w: q[3] });
        crate::animal::swim_tick::store_pose(self.world, self.e, at, Some(q));
    }
    fn water_and_terrain_surface(&mut self, p: V3) -> (f32, f32) {
        let water = self.water_surface(p);
        let terrain = self.world.get_resource::<crate::world::WorldInfo>().map_or(0.0, |w| w.height.height(p[0], p[2]));
        (water, terrain)
    }
    fn water_surface(&mut self, p: V3) -> f32 {
        crate::events::cargo::water_surface(self.world, p3(p))
    }
    fn sphere_cast(&mut self, origin: V3, radius: f32, dir: V3, max_distance: f32, mask: i32) -> Option<CastHit> {
        let phys = self.world.get_resource::<crate::physics::Physics>()?;
        let h = phys.world.spherecast(p3(origin), p3(dir), radius, max_distance, &QueryFilter::mask(mask))?;
        Some(CastHit { point: arr(h.point), normal: arr(h.normal), distance: h.distance })
    }
    fn point_on_circle(&self, center: V3, radius: f32, degrees: f32) -> V3 {
        rsf_npc::path_finder::point_on_circle(center, radius, degrees)
    }
    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        crate::rand::range(self.world, site, min, max)
    }
    fn has_close_connections(&mut self, p: V3, radius: f32) -> bool {
        crate::entity::close_connections::has_close_connections(self.world, p3(p).into(), radius)
    }
    fn players_in_sphere_fast(&mut self, p: V3, radius: f32) -> Vec<(u64, bool)> {
        crate::animal::players_in_sphere(self.world, p, radius).into_iter().map(|id| (id, false)).collect()
    }
    /// port: SimpleShark.ValidTarget
    #[crate::probe::hit]
    fn valid_target(&mut self, player: u64) -> bool {
        let Some(t) = self.player(player) else { return false };
        if crate::npc::ignored::all_players(self.world) || crate::npc::ignored::contains(self.world, t) {
            return false;
        }
        let (from, eyes) = (self.position(), arr(bounds::eyes_position(self.world, t)));
        let hidden = self
            .world
            .get_resource::<crate::physics::Physics>()
            .is_some_and(|p| p.world.raycast(p3(from), p3(direction(eyes, from)), distance(eyes, from), &QueryFilter::mask(SIGHT)).is_some());
        !hidden && self.swims(t)
    }
    fn player_eyes(&mut self, player: u64) -> Option<V3> {
        self.player(player).map(|t| arr(bounds::eyes_position(self.world, t)))
    }
    fn player_center_point(&mut self, player: u64) -> V3 {
        self.player(player).map_or([0.0; 3], |t| arr(bounds::center_point(self.world, t)))
    }
    fn bite(&mut self, player: u64, amount: f32) {
        if let Some(t) = self.player(player) {
            crate::combat::hurt_call::hurt_amount(self.world, t, amount, crate::combat::damage::BITE, Some(self.e), true);
        }
    }
    fn blood_cloud(&mut self, pos: V3) {
        let path = ctx::prefab(self.world, self.e).and_then(|p| Some(p.io.as_ref()?.get("bloodCloud")?.as_str()?.to_owned()));
        if let Some(path) = path {
            crate::combat::effects::run_at(self.world, &path, p3(pos), v3(0.0, 0.0, 1.0), 0);
        }
    }
    fn health_fraction(&mut self) -> f32 {
        crate::combat::state::health(self.world, self.e) / crate::combat::max_health::max_health(self.world, self.e)
    }
    fn restore_health(&mut self) {
        let max = crate::combat::max_health::max_health(self.world, self.e);
        crate::combat::hurt::set_health(self.world, self.e, max);
    }
    fn is_invoking_kill(&mut self) -> bool {
        false
    }
    fn invoke_kill(&mut self, _delay: f32) {}
    fn invoke_sleep_checks(&mut self) {
        if self.world.contains_resource::<crate::stability::LoadingSave>() {
            return;
        }
        crate::entity::invoke_handler::invoke_randomized(self.world, self.e, super::CHECK_SLEEP_STATE, 0.0, 1.0, 0.5);
    }
    fn set_flag_networked(&mut self, flag: u32, value: bool) {
        ctx::set(self.world, self.e, flag.cast_signed(), value);
    }
}
