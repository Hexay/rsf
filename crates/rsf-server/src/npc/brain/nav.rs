//! `Nav` for [`Live`]: the navigator, AIInformationZone points (truth npcs.json; handles =
//! `zone << 16 | cover << 15 | index`, zone + 1 so 0 is never one) and HumanNPC actions.

use rsf_ai::math::{V3, distance};
use rsf_npc::nav::{MovePointQuery, Nav, NavParams, Speed};

use super::{Facing, Live};

const COVER: u64 = 1 << 15;
/// `IsVisible`-style casts' masks the states pass are their own; Linecast ignores triggers.
const SIGHT_MASK: i32 = 1_218_519_041;

pub(super) fn point_handle(zone: usize, cover: bool, i: usize) -> u64 {
    ((zone as u64 + 1) << 16) | if cover { COVER } else { 0 } | i as u64
}

fn split(h: u64) -> (usize, bool, usize) {
    (((h >> 16) - 1) as usize, h & COVER != 0, (h & 0x7fff) as usize)
}

impl Live<'_> {
    fn point(&self, h: u64) -> Option<(V3, f32, f32, &[V3])> {
        let (z, cover, i) = split(h);
        let zone = self.data.zones.get(z)?;
        if cover {
            zone.cover_points.get(i).map(|c| (c.pos, 0.0, 0.0, &[][..]))
        } else {
            zone.move_points.get(i).map(|m| (m.pos, m.radius, m.wait_time, &m.look_at[..]))
        }
    }

    /// `AIPoint.InUse` by another than the owner.
    pub(super) fn used_by_other(&self, h: u64) -> bool {
        self.used.get(&h).is_some_and(|&(by, until)| by != self.uid && until > self.now())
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
    fn set_braking(&mut self, on: bool) {
        self.b.braking = on;
    }
    fn random_position_around(&mut self, center: V3, min: f32, max: f32) -> V3 {
        self.position_around(center, min, max)
    }
    fn best_roam_point(&mut self, anchor: V3, pos: V3, fwd: V3, max_home: f32, max_dist: f32) -> Option<u64> {
        self.roam_point(anchor, pos, fwd, max_home, max_dist)
    }
    fn information_zone(&mut self, pos: V3) -> Option<u64> {
        self.data.zones.iter().position(|z| !z.virtual_ && z.contains(pos)).map(|z| z as u64)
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
    // TODO: AIMovePointPath (truth zones' `paths`): FollowPath states find none.
    fn nav_path(&mut self) -> Option<u64> {
        None
    }
    fn zone_for_point(&mut self, pos: V3) -> Option<u64> {
        let zones = &self.data.zones;
        let inside = zones.iter().position(|z| !z.virtual_ && z.contains(pos));
        let nearest = || (0..zones.len()).min_by(|&a, &b| distance(zones[a].center, pos).total_cmp(&distance(zones[b].center, pos)));
        inside.or_else(nearest).map(|z| z as u64)
    }
    fn zone_nearest_path(&mut self, _zone: u64, _pos: V3) -> Option<u64> {
        None
    }
    fn path_nearest_index(&mut self, _path: u64, _pos: V3) -> i32 {
        -1
    }
    fn path_nearest_point(&mut self, _path: u64, _pos: V3) -> Option<u64> {
        None
    }
    fn path_next_index(&mut self, _path: u64, index: i32, _dir: &mut i32) -> i32 {
        index
    }
    fn path_point_at(&mut self, _path: u64, _index: i32) -> Option<u64> {
        None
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
        // TODO: BasePlayer.LastAttackedDir (set by OnAttacked)
        self.body_forward()
    }
    fn seconds_since_attacked(&mut self) -> f32 {
        crate::combat::hurt::seconds_since_attacked(self.w, self.e)
    }
    fn kill(&mut self) {
        if crate::combat::hurt::die(self.w, self.e) {
            crate::npc::corpse::on_killed(self.w, self.e);
        }
    }
    fn set_relaxed(&mut self, _on: bool) {}
    fn linecast(&mut self, a: V3, b: V3, mask: i32) -> bool {
        self.trace_hits(a, b, if mask == 0 { SIGHT_MASK } else { mask })
    }
}
