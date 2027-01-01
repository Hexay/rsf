//! [`ScientistEnv`] (and the Eqs sampling under it) for the scientist's host: its agent, its zone,
//! its anim flags.

use rsf_ai::agent::{Agent, NavPath, space};
use rsf_ai::animal::env::Gait;
use rsf_ai::animal::eqs::EqsEnv;
use rsf_ai::math::V3;
use rsf_ai::scientist::patrol::ScientistEnv;

use super::host::Host;
use crate::base::flags::{self, RESERVED3, RESERVED4};
use crate::combat::hurt::{Combat, seconds_since_attacked};
use crate::entity::Networkable;

/// `PlayerEyes.EyeOffset` (`SenseComponent.EyePosition` for a ScientistNPC2; TODO: DuckOffset).
const EYE_OFFSET: V3 = [0.0, 1.5, 0.0];
/// `Senses.Trace`'s patrol mask.
const PATROL_MASK: i32 = 1_218_519_041;

impl EqsEnv for Host {
    fn draw_range(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        crate::rand::range(&mut self.w, site, min, max)
    }

    fn donut_points(&mut self, center: V3, max_radius: f32, min_radius: f32, angle: f32, count: i32) -> Option<Vec<V3>> {
        let (a, nav) = (self.parts.agent.as_ref()?, self.nav.as_ref()?);
        a.donut(nav, center, max_radius, min_radius, angle, count)
    }

    fn shuffled(&mut self, points: Vec<V3>) -> Option<Vec<V3>> {
        // vanilla shuffles by Environment.TickCount (wall clock): any order is one of its
        Some(points)
    }
}

impl ScientistEnv for Host {
    fn draw_value(&mut self, site: &'static str) -> f32 {
        crate::rand::value(&mut self.w, site)
    }
    fn nav_position(&mut self) -> V3 {
        self.parts.agent.as_ref().map_or_else(|| self.pose(), Agent::next_position)
    }
    fn sample_position(&mut self, p: V3, max_distance: f32) -> Option<V3> {
        let (a, nav) = self.agent()?;
        a.sample(nav, p, max_distance)
    }
    /// port: Rust.Ai.Gen2.RustNavMeshAgent.IsInWater(Vector3)
    /// `WaterLevel.GetWaterDepth(waves: false, volumes: false) >= 0.3`; parented never.
    #[crate::probe::hit]
    fn in_water(&mut self, p: V3) -> bool {
        if crate::children::parent_of(&self.w, self.e).is_some() {
            return false;
        }
        let Some(l) = self.w.get_resource::<crate::world::layers::TerrainLayers>() else { return false };
        l.water_level(p[0], p[2]) - p[1] >= 0.3
    }
    fn has_path(&mut self) -> bool {
        self.parts.agent.as_ref().is_some_and(|a| a.following)
    }
    fn reset_path(&mut self) {
        if let Some(a) = &mut self.parts.agent {
            a.reset_path();
        }
    }
    fn gait_speed(&mut self, gait: Gait) -> f32 {
        self.parts.agent.as_ref().map_or(0.0, |a| a.p.speeds[gait.clamp(0, 5) as usize])
    }
    fn forward(&mut self) -> V3 {
        let q = self.parts.agent.as_ref().map_or([0.0, 0.0, 0.0, 1.0], |a| a.rotation);
        rsf_ai::math::rotate(q, [0.0, 0.0, 1.0])
    }
    /// port: Rust.Ai.Gen2.State_Patrol.Reset
    #[crate::probe::hit]
    fn patrol_reset(&mut self) {
        self.with_senses(|s, senses, w, _| s.clear_target(senses, w, true));
        self.parts.blackboard.clear();
        let Some(health) = self.w.get::<Combat>(self.e).map(|c| c.health) else { return };
        let max = self.w.get::<Networkable>(self.e).and_then(|n| self.w.resource::<crate::truth::Prefabs>().get(n.prefab_id)?.start_health);
        if let Some(max) = max.filter(|&m| m > 0.0 && health / m < 1.0)
            && seconds_since_attacked(&self.w, self.e) > 120.0
        {
            crate::combat::health_port::set_health_and_send(&mut self.w, self.e, max);
        }
    }
    /// port: NPCHumanoidAnimController.set_IsRelaxed
    /// port: NPCHumanoidAnimController.set_IsAiming
    #[crate::probe::hit]
    fn set_relaxed(&mut self, relaxed: bool) {
        flags::set(&mut self.w, self.e, RESERVED4, relaxed);
        flags::set(&mut self.w, self.e, RESERVED3, !relaxed);
        self.parts.gun.shooting.allow_shooting = !relaxed;
    }
    fn override_direction(&mut self) -> Option<V3> {
        self.parts.agent.as_ref().and_then(|a| a.override_dir)
    }
    fn set_override_direction(&mut self, d: Option<V3>) {
        if let Some(a) = &mut self.parts.agent {
            a.override_dir = d;
        }
    }
    fn remaining_distance(&mut self) -> f32 {
        self.parts.agent.as_ref().map_or(0.0, Agent::remaining_distance)
    }
    fn in_zone(&mut self, p: V3) -> bool {
        self.parts.zone.is_point_inside(p)
    }
    fn calculate_path(&mut self, dst: V3) -> Option<NavPath> {
        let (a, nav) = self.agent()?;
        a.calculate_path(nav, dst)
    }
    fn set_path(&mut self, path: NavPath) {
        let t = self.now as f32;
        if let Some((a, nav)) = self.agent() {
            a.set_path(nav, path, t);
        }
    }
    fn set_agent_speed(&mut self, v: f32) {
        if let Some(a) = &mut self.parts.agent {
            a.desired = v;
        }
    }
    fn last_valid_path(&mut self) -> Vec<V3> {
        self.parts.agent.as_ref().map_or_else(Vec::new, |a| a.last_valid_path.clone())
    }
    fn nav_to_world(&mut self, p: V3) -> V3 {
        space::to_world(self.parts.agent.as_ref().and_then(|a| a.space.as_ref()), p)
    }
    fn nav_to_world_dir(&mut self, d: V3) -> V3 {
        space::dir_to_world(self.parts.agent.as_ref().and_then(|a| a.space.as_ref()), d)
    }
    /// port: Rust.Ai.Gen2.SenseComponent.Trace
    /// `GamePhysics.Trace(Ray(origin + EyeOffset, dir), 0, |dir|, mask)`: the hit's normal.
    #[crate::probe::hit]
    fn eye_trace(&mut self, origin: V3, dir: V3) -> Option<V3> {
        let ph = self.w.get_resource::<crate::physics::Physics>()?;
        let o = rsf_physics::v3(origin[0] + EYE_OFFSET[0], origin[1] + EYE_OFFSET[1], origin[2] + EYE_OFFSET[2]);
        let d = rsf_physics::v3(dir[0], dir[1], dir[2]);
        let len = crate::math::unity::magnitude(d);
        if len <= 0.0 {
            return None;
        }
        let h = ph.game().trace(o, crate::math::unity::normalized_v(d), 0.0, len, PATROL_MASK, None)?;
        Some([h.normal.x, h.normal.y, h.normal.z])
    }
    fn death_effect(&mut self) {}
}
