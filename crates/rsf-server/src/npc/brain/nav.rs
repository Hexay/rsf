//! `Nav` for [`Live`]: the navigator, AIInformationZone points (truth npcs.json; handles =
//! `zone << 16 | cover << 15 | index`, zone + 1 so 0 is never one) and HumanNPC actions.

use rsf_ai::math::V3;
use rsf_npc::nav::{MovePointQuery, Nav, NavParams, Speed};

use super::data::split;
use super::{Facing, Live};

/// `IsVisible`-style casts' masks the states pass are their own; Linecast ignores triggers.
const SIGHT_MASK: i32 = 1_218_519_041;

impl Live<'_> {
    fn point(&self, h: u64) -> Option<(V3, f32, f32, Vec<V3>)> {
        let (z, cover, i) = split(h);
        let zone = self.zone(z)?;
        if cover {
            zone.cover_points.get(i).map(|c| (c.pos, 0.0, 0.0, Vec::new()))
        } else {
            zone.move_points.get(i).map(|m| (m.pos, m.radius, m.wait_time, m.look_at.clone()))
        }
    }

    pub(super) fn trace_hits(&self, a: V3, b: V3, mask: i32) -> bool {
        let (a, b) = (rsf_physics::v3(a[0], a[1], a[2]), rsf_physics::v3(b[0], b[1], b[2]));
        let d = b - a;
        let len = d.length();
        let Some(ph) = self.w.get_resource::<crate::physics::Physics>() else { return false };
        len > 0.0 && ph.game().trace(a, d * (1.0 / len), 0.0, len, mask, None).is_some()
    }

    pub(super) fn ammo_fraction_left(&self) -> f32 {
        super::arms::ammo_fraction(self.w, self.e)
    }
}

impl Nav for Live<'_> {
    fn nav_params(&self) -> NavParams {
        self.b.class.prefab.nav
    }
    fn set_destination(&mut self, pos: V3, speed: Speed, update_interval: f32) -> bool {
        let mut n = std::mem::take(&mut self.b.navigator);
        let ok = n.set_destination_speed(self, pos, speed, update_interval, 0.0);
        self.b.navigator = n;
        if tracing::enabled!(target: "rsf_server::npc", tracing::Level::DEBUG) {
            let (f, at) = (self.w.resource::<crate::sim::SimTime>().frame, self.w.get::<crate::entity::Transform>(self.e).map(|t| t.position));
            tracing::debug!(target: "rsf_server::npc", "npc dest f{f} {} at {at:?} -> {pos:?} {ok}", self.uid);
        }
        ok
    }
    fn stop(&mut self) {
        let mut n = std::mem::take(&mut self.b.navigator);
        n.stop(self);
        self.b.navigator = n;
    }
    fn moving(&mut self) -> bool {
        self.b.navigator.moving()
    }
    fn set_current_speed(&mut self, speed: Speed) {
        self.b.navigator.current_speed_fraction = self.b.navigator.speed_fraction(speed);
    }
    fn set_facing_entity(&mut self, id: u64) {
        self.b.facing = Facing::Entity(id);
    }
    fn set_facing_direction(&mut self, dir: V3) {
        self.b.facing = Facing::Direction(rsf_ai::math::normalized(dir));
    }
    fn clear_facing_override(&mut self) {
        self.b.facing = Facing::None;
    }
    /// port: BaseNavigator.SetBrakingEnabled
    #[crate::probe::hit]
    fn set_braking(&mut self, on: bool) {
        if let Some(a) = &mut self.b.agent {
            a.set_auto_braking(on);
        }
    }
    fn random_position_around(&mut self, center: V3, min: f32, max: f32) -> V3 {
        self.position_around(center, min, max)
    }
    fn best_roam_point(&mut self, anchor: V3, pos: V3, fwd: V3, max_home: f32, max_dist: f32) -> Option<u64> {
        self.roam_point(anchor, pos, fwd, max_home, max_dist)
    }
    fn information_zone(&mut self, pos: V3) -> Option<u64> {
        self.information_zone_at(pos).map(|z| z as u64)
    }
    fn best_move_point_near(&mut self, zone: u64, target: u64, max_range: f32, q: MovePointQuery) -> Option<u64> {
        self.move_point_near(zone as usize, target, max_range, q)
    }
    fn best_cover_point(&mut self, zone: u64, pos: V3, hide_from: V3, min: f32, max: f32) -> Option<u64> {
        self.cover_point(zone as usize, pos, hide_from, min, max)
    }
    fn point_position(&mut self, point: u64) -> V3 {
        self.point(point).map_or([0.0; 3], |p| p.0)
    }
    fn point_radius(&mut self, point: u64) -> f32 {
        self.point(point).map_or(0.0, |p| p.1)
    }
    fn set_used_by(&mut self, point: u64, duration: Option<f32>) {
        let until = duration.map_or(f32::INFINITY, |d| self.now() + d);
        self.used.insert(point, (self.uid, until));
    }
    fn clear_if_used_by(&mut self, point: u64) {
        if self.used.get(&point).is_some_and(|u| u.0 == self.uid) {
            self.used.remove(&point);
        }
    }
    /// `BaseNavigator.Path`: set by an `NPCSpawner` only (none spawns ours).
    fn nav_path(&mut self) -> Option<u64> {
        None
    }
    fn zone_for_point(&mut self, pos: V3) -> Option<u64> {
        super::zones::for_point(&self.data.zones, pos).map(|z| z as u64)
    }
    fn zone_nearest_path(&mut self, zone: u64, pos: V3) -> Option<u64> {
        self.nearest_path(zone as usize, pos)
    }
    fn path_nearest_index(&mut self, path: u64, pos: V3) -> i32 {
        self.path_nearest(path, pos)
    }
    fn path_nearest_point(&mut self, path: u64, pos: V3) -> Option<u64> {
        let i = self.path_nearest(path, pos);
        self.path_point(path, i)
    }
    fn path_next_index(&mut self, path: u64, index: i32, dir: &mut i32) -> i32 {
        self.path_next(path, index, dir)
    }
    fn path_point_at(&mut self, path: u64, index: i32) -> Option<u64> {
        self.path_point(path, index)
    }
    fn point_has_look_at_points(&mut self, point: u64) -> bool {
        self.point(point).is_some_and(|p| !p.3.is_empty())
    }
    fn point_random_look_at(&mut self, point: u64) -> Option<V3> {
        let n = self.point(point)?.3.len() as i32;
        let i = crate::rand::range_int(self.w, "AIMovePoint.GetRandomLookAtPoint", 0, n);
        self.point(point)?.3.get(i as usize).copied()
    }
    fn point_wait_time(&mut self, point: u64) -> f32 {
        self.point(point).map_or(0.0, |p| p.2)
    }
    // TODO: HumanNPC.SetDucked's modelState + SendNetworkUpdate, gestures, Relaxed, healing.
    fn set_ducked(&mut self, _on: bool) {}
    fn start_gesture(&mut self, _id: u32) {}
    fn cancel_gesture(&mut self) {}
    fn ammo_fraction_remaining(&mut self) -> f32 {
        self.ammo_fraction_left()
    }
    fn attempt_reload(&mut self) {
        super::arms::attempt_reload(self);
    }
    fn has_healing_item(&mut self) -> bool {
        false
    }
    fn use_healing_item(&mut self) {}
    fn health_fraction(&mut self) -> f32 {
        self.health_of(self.e).1
    }
    fn eyes_body_forward(&mut self) -> V3 {
        self.body_forward()
    }
    fn last_attacked_dir(&mut self) -> V3 {
        let s = self.w.get::<crate::combat::state::CombatState>(self.e);
        s.and_then(|s| s.last_attacked_dir).map_or([0.0; 3], super::host::pv)
    }
    fn seconds_since_attacked(&mut self) -> f32 {
        crate::combat::hurt::seconds_since_attacked(self.w, self.e)
    }
    fn kill(&mut self) {
        if crate::combat::hurt::die(self.w, self.e) {
            crate::npc::corpse::on_killed(self.w, self.e);
        }
    }
    fn mount_apc(&mut self, apc: Option<u64>) {
        super::events_api::mount_apc(self, apc)
    }
    fn set_relaxed(&mut self, _on: bool) {}
    fn linecast(&mut self, a: V3, b: V3, mask: i32) -> bool {
        self.trace_hits(a, b, if mask == 0 { SIGHT_MASK } else { mask })
    }
}
