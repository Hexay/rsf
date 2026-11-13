//! Point and position pickers the states ask for (`HumanPathFinder`, `BasePathFinder`,
//! `AIInformationZone`). TODO: route each through rsf-npc's ports; until then the vanilla
//! failure answer (no point, the fallback position).

use rsf_ai::math::V3;
use rsf_npc::nav::MovePointQuery;

use super::Live;

impl Live<'_> {
    pub(super) fn position_around(&mut self, center: V3, _min: f32, _max: f32) -> V3 {
        center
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
