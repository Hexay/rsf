//! Point and position pickers the states ask for (`HumanPathFinder`, `BasePathFinder`,
//! `AIInformationZone`). `GetRandomPositionAround` runs rsf-npc's port; TODO: the zone,
//! roam-point and roam/flee ports (`rsf_npc::{zone, roam_point, path_finder}`) need `ZoneHost` /
//! `PathHost` here; until then the vanilla failure answer (no point, the fallback position).

use rsf_ai::math::V3;
use rsf_npc::draws::Draws;
use rsf_npc::nav::MovePointQuery;

use super::Live;

impl Draws for Live<'_> {
    fn range(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        crate::rand::range(self.w, site, min, max)
    }
    fn range_int(&mut self, site: &'static str, min: i32, max: i32) -> i32 {
        crate::rand::range_int(self.w, site, min, max)
    }
    fn inside_unit_circle(&mut self, site: &'static str) -> (f32, f32) {
        crate::rand::inside_unit_circle(self.w, site)
    }
}

impl Live<'_> {
    pub(super) fn position_around(&mut self, center: V3, min: f32, max: f32) -> V3 {
        rsf_npc::path_finder::random_position_around(self, center, min, max)
    }

    pub(super) fn roam_point(&mut self, _anchor: V3, _pos: V3, _fwd: V3, _max_home: f32, _max_dist: f32) -> Option<u64> {
        None
    }

    pub(super) fn move_point_near(&mut self, _zone: usize, _target: u64, _max_range: f32, _q: MovePointQuery) -> Option<u64> {
        None
    }

    pub(super) fn cover_point(&mut self, _zone: usize, _pos: V3, _hide_from: V3, _min: f32, _max: f32) -> Option<u64> {
        None
    }

    pub(super) fn roam_position(&mut self, _anchor: V3, fallback: V3, _min: f32, _max: f32, _from_anchor: bool) -> V3 {
        fallback
    }

    pub(super) fn flee_position(&mut self, _threat: V3, _fallback: V3, _min: f32, _max: f32) -> Option<V3> {
        None
    }
}
