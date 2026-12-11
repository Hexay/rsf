//! `SimpleShark` (rsf_ai's port) at spawn: ServerInit's water clamp, its shrinkwrapped patrol ring
//! (64 draws) and `InvokeRandomized(CheckSleepState, 0, 1, 0.5)`.
//! TODO(exact): `Update`'s Think isn't run, so the patrol path and `sleeping` aren't kept; the
//! CheckSleepState invoke is cadence only.

use bevy_ecs::prelude::*;
use rsf_ai::animal::shark::{CastHit, SharkConvars, SharkEnv, SimpleShark};
use rsf_physics::QueryFilter;

use crate::entity::{Networkable, Transform};
use crate::truth::Prefabs;

pub const CHECK_SLEEP_STATE: &str = "SimpleShark.CheckSleepState";

/// One shark's ServerInit reach into the world.
struct Host<'w> {
    world: &'w mut World,
    e: Entity,
}

fn v(p: rsf_ai::math::V3) -> crate::math::Vec3 {
    crate::math::Vec3::new(p[0], p[1], p[2])
}

impl SharkEnv for Host<'_> {
    fn convars(&self) -> SharkConvars {
        SharkConvars::default()
    }
    fn is_server(&self) -> bool {
        true
    }
    fn realtime(&self) -> f32 {
        crate::clocks::vanilla::time(self.world) as f32
    }
    fn delta_time(&self) -> f32 {
        0.0
    }
    fn position(&mut self) -> rsf_ai::math::V3 {
        self.world.get::<Transform>(self.e).map_or([0.0; 3], |t| [t.position.x, t.position.y, t.position.z])
    }
    fn set_position(&mut self, p: rsf_ai::math::V3) {
        if let Some(mut t) = self.world.get_mut::<Transform>(self.e) {
            t.position = v(p);
        }
        crate::entity::colliders::move_colliders(self.world, self.e);
    }
    fn rotation(&mut self) -> [f32; 4] {
        [0.0, 0.0, 0.0, 1.0]
    }
    fn set_rotation(&mut self, _q: [f32; 4]) {}
    fn water_and_terrain_surface(&mut self, p: rsf_ai::math::V3) -> (f32, f32) {
        let water = self.water_surface(p);
        let terrain = self.world.get_resource::<crate::world::WorldInfo>().map_or(0.0, |w| w.height.height(p[0], p[2]));
        (water, terrain)
    }
    fn water_surface(&mut self, p: rsf_ai::math::V3) -> f32 {
        crate::events::cargo::water_surface(self.world, rsf_physics::v3(p[0], p[1], p[2]))
    }
    fn sphere_cast(&mut self, origin: rsf_ai::math::V3, radius: f32, dir: rsf_ai::math::V3, max_distance: f32, mask: i32) -> Option<CastHit> {
        let phys = self.world.get_resource::<crate::physics::Physics>()?;
        let o = rsf_physics::v3(origin[0], origin[1], origin[2]);
        let d = rsf_physics::v3(dir[0], dir[1], dir[2]);
        let h = phys.world.spherecast(o, d, radius, max_distance, &QueryFilter::mask(mask))?;
        Some(CastHit { point: [h.point.x, h.point.y, h.point.z], normal: [h.normal.x, h.normal.y, h.normal.z], distance: h.distance })
    }
    fn point_on_circle(&self, center: rsf_ai::math::V3, radius: f32, degrees: f32) -> rsf_ai::math::V3 {
        rsf_npc::path_finder::point_on_circle(center, radius, degrees)
    }
    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        crate::rand::range(self.world, site, min, max)
    }
    fn has_close_connections(&mut self, p: rsf_ai::math::V3, radius: f32) -> bool {
        crate::entity::close_connections::has_close_connections(self.world, v(p), radius)
    }
    fn players_in_sphere_fast(&mut self, _p: rsf_ai::math::V3, _radius: f32) -> Vec<(u64, bool)> {
        Vec::new()
    }
    fn valid_target(&mut self, _player: u64) -> bool {
        false
    }
    fn player_eyes(&mut self, _player: u64) -> Option<rsf_ai::math::V3> {
        None
    }
    fn player_center_point(&mut self, _player: u64) -> rsf_ai::math::V3 {
        [0.0; 3]
    }
    fn bite(&mut self, _player: u64, _amount: f32) {}
    fn blood_cloud(&mut self, _pos: rsf_ai::math::V3) {}
    fn health_fraction(&mut self) -> f32 {
        1.0
    }
    fn restore_health(&mut self) {}
    fn is_invoking_kill(&mut self) -> bool {
        false
    }
    fn invoke_kill(&mut self, _delay: f32) {}
    fn invoke_sleep_checks(&mut self) {
        crate::entity::invoke_handler::invoke_randomized(self.world, self.e, CHECK_SLEEP_STATE, 0.0, 1.0, 0.5);
    }
    fn set_flag_networked(&mut self, _flag: u32, _value: bool) {}
}

/// port: SimpleShark.ServerInit (a restored shark's invoke comes from the start list: no handler
/// exists at load, and its patrol draws were vanilla's boot ones).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(n) = world.get::<Networkable>(e) else { return };
    if !world.resource::<Prefabs>().get(n.prefab_id).is_some_and(|i| i.is("SimpleShark")) || world.contains_resource::<crate::stability::LoadingSave>() {
        return;
    }
    SimpleShark::default().server_init(&mut Host { world, e });
}
