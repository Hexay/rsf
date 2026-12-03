//! `AIInformationZone` lookups for [`Live`] (`GetForPoint`, `HumanNPC.GetInformationZone`'s 5 s
//! cache, `AIMovePointPath`s) and the zone pickers' engine (`rsf_npc::zone::ZoneHost`): point
//! claims, players, `CanSeeTarget`, LOS.

use rsf_ai::math::{V3, distance, sub};
use rsf_npc::zone::ZoneHost;

use super::Live;
use super::data::{Zone, split};
use crate::entity::bounds::{center_point, eyes_position, world_eye_position};
use crate::entity::guards::visible_specific_layers;
use crate::entity::{Networkable, Transform};

/// `HumanNPC.CanSeeTarget`'s mask; an `AdditionalLosBlockingLayer` adds its layer.
const SEE_MASK: i32 = 1_218_519_041;
const HUMAN_NPCS: [&str; 1] = ["HumanNPC"];

/// `Vector3.SqrMagnitude`.
fn sqr_magnitude(v: V3) -> f32 {
    v[0] * v[0] + v[1] * v[1] + v[2] * v[2]
}

/// port: AIInformationZone.GetForPoint
/// (fallBackToNearest: the nearest non-virtual zone by transform position, `zones[0]` first).
#[crate::probe::hit]
pub fn for_point(zones: &[Zone], p: V3) -> Option<usize> {
    if let Some(i) = zones.iter().position(|z| !z.virtual_ && z.contains(p)) {
        return Some(i);
    }
    let mut best = (f32::INFINITY, 0);
    for (i, z) in zones.iter().enumerate().filter(|(_, z)| !z.virtual_) {
        let d = distance(z.position, p);
        if d < best.0 {
            best = (d, i);
        }
    }
    zones.get(best.1).filter(|z| !z.virtual_).map(|_| best.1)
}

fn path_handle(zone: usize, path: usize) -> u64 {
    ((zone as u64 + 1) << 16) | path as u64
}

impl Live<'_> {
    /// port: HumanNPC.GetInformationZone
    #[crate::probe::hit]
    pub(super) fn information_zone_at(&mut self, p: V3) -> Option<usize> {
        if let Some(v) = self.virtual_zone() {
            return Some(v);
        }
        let now = self.now();
        if self.b.info_zone.is_none() || now > self.b.next_zone_search {
            self.b.info_zone = for_point(&self.data.zones, p);
            self.b.next_zone_search = now + 5.0;
        }
        self.b.info_zone
    }

    pub(super) fn path_of(&self, h: u64) -> Option<(&Zone, &super::data::MovePath)> {
        let (z, _, i) = split(h);
        let zone = self.data.zones.get(z)?;
        Some((zone, zone.paths.get(i)?))
    }

    /// port: AIInformationZone.GetNearestPath
    #[crate::probe::hit]
    pub(super) fn nearest_path(&self, zone: usize, p: V3) -> Option<u64> {
        let z = self.data.zones.get(zone)?;
        let mut best = (f32::MAX, None);
        for (pi, path) in z.paths.iter().enumerate() {
            for &k in &path.points {
                let d = z.move_points.get(k).map_or(f32::MAX, |m| sqr_magnitude(sub(m.pos, p)));
                if d < best.0 {
                    best = (d, Some(path_handle(zone, pi)));
                }
            }
        }
        best.1
    }

    /// port: AIMovePointPath.FindNearestPointIndex
    #[crate::probe::hit]
    pub(super) fn path_nearest(&self, h: u64, p: V3) -> i32 {
        let Some((z, path)) = self.path_of(h) else { return 0 };
        let mut best = (f32::MAX, 0);
        for (n, &k) in path.points.iter().enumerate() {
            let d = z.move_points.get(k).map_or(f32::MAX, |m| sqr_magnitude(sub(p, m.pos)));
            if d < best.0 {
                best = (d, n as i32);
            }
        }
        best.1
    }

    /// port: AIMovePointPath.GetPointAtIndex (the move point's handle)
    #[crate::probe::hit]
    pub(super) fn path_point(&self, h: u64, index: i32) -> Option<u64> {
        let (zi, _, _) = split(h);
        let (_, path) = self.path_of(h)?;
        let k = *path.points.get(usize::try_from(index).ok()?)?;
        Some(super::data::handle(zi, false, k))
    }

    /// port: AIMovePointPath.GetNextPointIndex
    #[crate::probe::hit]
    pub(super) fn path_next(&self, h: u64, current: i32, dir: &mut i32) -> i32 {
        let Some((_, path)) = self.path_of(h) else { return current };
        let count = path.points.len() as i32;
        let n = current + if *dir == 0 { 1 } else { -1 };
        if n < 0 {
            if path.looped {
                return count - 1;
            }
            *dir = 0;
            return 1;
        }
        if n >= count {
            if path.looped {
                return 0;
            }
            *dir = 1;
            return count - 2;
        }
        n
    }

    fn type_is(&self, id: u64, names: &[&str]) -> bool {
        let Some(e) = self.ent(id) else { return false };
        self.w.get::<Networkable>(e).and_then(|n| self.w.resource::<crate::truth::Prefabs>().get(n.prefab_id)).is_some_and(|p| names.iter().any(|t| p.is(t)))
    }

    /// port: BasePlayer.IsPlayerVisibleToUs
    /// From the NPC's eyes + `from_offset` to any of the target's centre, feet or eyes, and back.
    #[crate::probe::hit]
    pub(super) fn player_visible(&self, npc: u64, target: u64, from_offset: V3) -> bool {
        let (Some(me), Some(t)) = (self.ent(npc), self.ent(target)) else { return false };
        let o = rsf_physics::v3(from_offset[0], from_offset[1], from_offset[2]);
        let from = world_eye_position(self.w, me) + o;
        let feet = self.w.get::<Transform>(t).map_or(from, |tf| tf.position.into());
        let points = [center_point(self.w, t), feet, eyes_position(self.w, t)];
        let mask = match crate::spawn_group::members::los_blocking_layer(self.w, me) {
            0 => SEE_MASK,
            l => SEE_MASK | 1 << l,
        };
        points.iter().any(|&p| visible_specific_layers(self.w, t, from, p, mask)) && points.iter().any(|&p| visible_specific_layers(self.w, me, p, from, mask))
    }
}

impl ZoneHost for Live<'_> {
    fn position(&mut self, id: u64) -> Option<V3> {
        self.pos_of(id)
    }
    fn point_user(&mut self, point: u64) -> Option<u64> {
        let now = self.now();
        self.used.get(&point).filter(|u| u.1 > now).map(|u| u.0)
    }
    fn is_player(&mut self, id: u64) -> bool {
        self.ent(id).is_some_and(|e| self.is_player_like(e))
    }
    fn is_human_npc(&mut self, id: u64) -> bool {
        self.type_is(id, &HUMAN_NPCS)
    }
    fn can_see_target(&mut self, npc: u64, target: u64, from_offset: V3) -> bool {
        // HumanNPC.CanSeeTarget: a non-player is always seen
        !self.is_player(target) || self.player_visible(npc, target, from_offset)
    }
    fn linecast(&mut self, a: V3, b: V3, mask: i32) -> bool {
        self.trace_hits(a, b, mask)
    }
    fn ocean_level(&mut self) -> f32 {
        0.0
    }
    fn use_grid(&mut self) -> bool {
        true
    }
}
