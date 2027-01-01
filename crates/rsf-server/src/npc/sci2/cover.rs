//! The information zone's cover points for a hiding scientist: the Gen1 brains' zones and claims
//! (`npc::brain`), asked by a [`Host`].

use rsf_ai::math::V3;
use rsf_npc::ai_point::PointHost;
use rsf_npc::draws::Draws;
use rsf_npc::zone::{CoverQuery, ZoneHost, best_cover_point};

use super::host::Host;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::npc::brain::data::split;
use crate::npc::brain::zone_for_point;

impl Host {
    fn uid(&self) -> u64 {
        self.w.get::<Networkable>(self.e).map_or(0, |n| n.id.0)
    }

    /// `InfoZone.GetBestCoverPoint(Owner.transform.position, hideFrom, 0, maxRange, Owner)`.
    pub(super) fn cover_point(&mut self, hide_from: V3, max_range: f32) -> Option<(u64, V3)> {
        let at = self.parts.agent.as_ref().map_or_else(|| self.pose(), |a| a.position);
        if self.parts.info_zone.is_none() {
            self.parts.info_zone = zone_for_point(&self.npc.data.zones, at);
        }
        let zi = self.parts.info_zone?;
        let mut zone = std::mem::take(self.npc.zones.get_mut(zi)?);
        let q = CoverQuery { min_range: 0.0, max_range, for_object: Some(self.uid()), allow_object_to_reuse: true };
        let best = best_cover_point(&mut zone, self, at, hide_from, q);
        self.npc.zones[zi] = zone;
        let point = best?;
        let (z, _, i) = split(point);
        Some((point, self.npc.data.zones.get(z)?.cover_points.get(i)?.pos))
    }

    /// `AIPoint.SetUsedBy(Owner)` / `ClearIfUsedBy(Owner)`.
    pub(super) fn claim_cover(&mut self, point: u64, on: bool) {
        let (me, now) = (Some(self.uid()), self.now as f32);
        let mut p = self.npc.used.at(point, now);
        match on {
            true => p.set_used_by(me),
            false => p.clear_if_used_by(self, me),
        }
        self.npc.used.put(p);
    }
}

impl PointHost for Host {
    fn alive(&mut self, ent: u64) -> bool {
        self.w.resource::<NetIndex>().0.contains_key(&NetId(ent))
    }
    // a hiding scientist claims without a duration: no ClearUsed invoke is its own
    fn cancel_clear_used(&mut self, _: u64) {}
    fn invoke_clear_used(&mut self, _: u64, _: f32) {}
}

impl Draws for Host {
    fn range(&mut self, site: &'static str, min: f32, max: f32) -> f32 {
        crate::rand::range(&mut self.w, site, min, max)
    }
    fn range_int(&mut self, site: &'static str, min: i32, max: i32) -> i32 {
        crate::rand::range_int(&mut self.w, site, min, max)
    }
    fn inside_unit_circle(&mut self, site: &'static str) -> (f32, f32) {
        crate::rand::inside_unit_circle(&mut self.w, site)
    }
}

/// `GetBestCoverPoint` asks for the grid and the points' users; the rest is the move points' picker's.
impl ZoneHost for Host {
    fn position(&mut self, id: u64) -> Option<V3> {
        rsf_ai::scientist::target::TargetEnv::entity_position(self, id)
    }
    fn point_user(&mut self, point: u64) -> Option<u64> {
        let user = self.npc.used.at(point, self.now as f32).current_user;
        user.filter(|&u| self.alive(u))
    }
    fn is_player(&mut self, id: u64) -> bool {
        rsf_ai::scientist::target::TargetEnv::non_npc_player(self, id)
    }
    fn is_human_npc(&mut self, _: u64) -> bool {
        false
    }
    fn can_see_target(&mut self, _: u64, _: u64, _: V3) -> bool {
        false
    }
    fn linecast(&mut self, a: V3, b: V3, mask: i32) -> bool {
        crate::animal::brain::sight::occluded(&self.w, a, b, mask)
    }
    fn ocean_level(&mut self) -> f32 {
        0.0
    }
    fn use_grid(&mut self) -> bool {
        true
    }
}
