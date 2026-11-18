//! Point and position pickers the states ask for, run through rsf-npc's ports: the zone's
//! `GetBestMovePointNear` / `GetBestCoverPoint`, `HumanPathFinder.GetBestRoamPoint` and
//! `BasePathFinder`'s roam/flee/random positions over [`PathHost`] (the agent's navmesh sample,
//! the map's biome/topology/water layers).

use rsf_ai::math::V3;
use rsf_npc::draws::Draws;
use rsf_npc::nav::MovePointQuery;
use rsf_npc::path_finder::{self, PathHost};
use rsf_npc::roam_point::{RoamQuery, best_roam_point};
use rsf_npc::zone::{CoverQuery, MoveQuery, Zone, best_cover_point, best_move_point_near};

use super::Live;
use crate::world::layers::TerrainLayers;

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
    /// Runs `f` over zone `zi`'s picker state (taken out of the shared list for the call).
    fn with_zone<R>(&mut self, zi: usize, f: impl FnOnce(&mut Zone, &mut Self) -> R) -> Option<R> {
        if let Some(mut z) = self.virtual_picker(zi) {
            return Some(f(&mut z, self));
        }
        let mut z = std::mem::take(self.zones.get_mut(zi)?);
        let r = f(&mut z, self);
        self.zones[zi] = z;
        Some(r)
    }

    pub(super) fn position_around(&mut self, center: V3, min: f32, max: f32) -> V3 {
        path_finder::random_position_around(self, center, min, max)
    }

    /// `HumanPathFinder.GetBestRoamPoint` (public overload: the zone at `pos`).
    pub(super) fn roam_point(&mut self, anchor: V3, pos: V3, fwd: V3, max_home: f32, max_dist: f32) -> Option<u64> {
        let zi = self.information_zone_at(pos)?;
        let q = RoamQuery { anchor, current: pos, direction: fwd, clamp_distance: max_home, lookup_max_range: max_dist };
        self.with_zone(zi, |z, h| {
            let r = best_roam_point(Some(z), h, q);
            if tracing::enabled!(target: "rsf_server::npc", tracing::Level::TRACE) {
                let near: Vec<_> = z.moves.iter().filter(|p| rsf_ai::math::distance(p.pos, anchor) < 8.0).map(|p| (p.id, p.pos, p.active, h.used.get(&p.id).copied())).collect();
                tracing::trace!(target: "rsf_server::npc", "npc roampick {} anchor {anchor:?} pos {pos:?} fwd {fwd:?} home {max_home} max {max_dist} -> {r:?} near {near:?}", h.uid);
            }
            r
        }).flatten()
    }

    /// `GetBestMovePointNear(target, owner, 0, maxRange, checkLOS: true, owner, …)`.
    pub(super) fn move_point_near(&mut self, zi: usize, target: u64, max_range: f32, q: MovePointQuery) -> Option<u64> {
        let me = self.uid;
        let q = MoveQuery { min_range: 0.0, max_range, check_los: true, for_object: Some(me), return_closest: q.return_closest, return_random: q.return_random };
        self.with_zone(zi, |z, h| best_move_point_near(z, h, Some(target), Some(me), q)).flatten()
    }

    /// `GetBestCoverPoint(pos, hideFrom, min, max, owner)` (allowObjectToReuse defaults true).
    pub(super) fn cover_point(&mut self, zi: usize, pos: V3, hide_from: V3, min: f32, max: f32) -> Option<u64> {
        let q = CoverQuery { min_range: min, max_range: max, for_object: Some(self.uid), allow_object_to_reuse: true };
        self.with_zone(zi, |z, h| best_cover_point(z, h, pos, hide_from, q)).flatten()
    }

    pub(super) fn roam_position(&mut self, anchor: V3, fallback: V3, min: f32, max: f32, from_anchor: bool) -> V3 {
        if from_anchor {
            path_finder::best_roam_position_from_anchor(self, anchor, fallback, min, max)
        } else {
            path_finder::best_roam_position(self, anchor, fallback, min, max)
        }
    }

    /// None = vanilla's false (its `out result` unused by the callers).
    pub(super) fn flee_position(&mut self, from: u64, min: f32, max: f32) -> Option<V3> {
        path_finder::best_flee_position(self, Some(from), min, max).ok()
    }

    fn layers_at<R>(&self, p: V3, f: impl FnOnce(&TerrainLayers, f32, f32) -> R) -> Option<R> {
        let l = self.w.get_resource::<TerrainLayers>()?;
        Some(f(l, l.normalize(p[0]), l.normalize(p[2])))
    }

    fn topology_has(&self, p: V3, mask: i32) -> bool {
        self.layers_at(p, |l, x, z| l.topology.topology(x, z) & mask != 0).unwrap_or(false)
    }

    fn biome_has(&self, p: V3, mask: i32) -> bool {
        self.layers_at(p, |l, x, z| l.biome.max_type(x, z, -1) & mask != 0).unwrap_or(false)
    }
}

impl PathHost for Live<'_> {
    fn navigator_position(&mut self) -> V3 {
        self.me()
    }
    fn position(&mut self, id: u64) -> Option<V3> {
        self.pos_of(id)
    }
    /// port: BaseNavigator.GetNearestNavmeshPosition
    #[crate::probe::hit]
    fn nearest_navmesh_position(&mut self, target: V3, max_range: f32) -> Option<V3> {
        let (a, nav) = (self.b.agent.as_mut()?, self.nav?);
        a.sample(nav, target, max_range)
    }
    /// port: BaseNavigator.IsPositionABiomeRequirement
    #[crate::probe::hit]
    fn is_position_a_biome_requirement(&mut self, p: V3) -> bool {
        let m = self.b.class.path.biome_requirement;
        m == 0 || self.biome_has(p, m)
    }
    /// port: BaseNavigator.IsAcceptableWaterDepth
    /// `GetOverallWaterDepth(waves, no volumes)` = max(0, water level − terrain height).
    #[crate::probe::hit]
    fn is_acceptable_water_depth(&mut self, p: V3) -> bool {
        let ground = self.w.get_resource::<crate::world::WorldInfo>().map_or(0.0, |w| w.height.height(p[0], p[2]));
        let level = self.layers_at(p, |l, _, _| l.water_level(p[0], p[2])).unwrap_or(f32::MIN);
        (level - ground).max(0.0) <= self.b.class.path.max_water_depth
    }
    /// port: BaseNavigator.IsPositionPreventTopology
    #[crate::probe::hit]
    fn is_position_prevent_topology(&mut self, p: V3) -> bool {
        self.topology_has(p, self.b.class.path.topology_prevent)
    }
    /// port: BaseNavigator.IsPositionABiomePreference
    #[crate::probe::hit]
    fn is_position_a_biome_preference(&mut self, p: V3) -> bool {
        let c = self.b.class.path;
        !c.use_biome_preference || self.biome_has(p, c.biome_preference)
    }
    /// port: BaseNavigator.IsPositionATopologyPreference
    #[crate::probe::hit]
    fn is_position_a_topology_preference(&mut self, p: V3) -> bool {
        self.topology_has(p, self.b.class.path.topology_preference)
    }
}
