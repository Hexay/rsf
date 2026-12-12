//! `NpcZone` (an OBB an NPC keeps to; all zones in `Awake` order) and `NpcZoneComponent`.

use rsf_physics::vanilla::{Bounds, Obb};
use rsf_physics::{quat, v3};

use crate::math::{self, V3};

#[derive(Debug, Clone, PartialEq)]
pub struct NpcZone {
    pub position: V3,
    pub rotation: [f32; 4],
    pub scale: V3,
    /// Default `Bounds(zero, (10, 3.5, 10))`.
    pub bounds_center: V3,
    pub bounds_size: V3,
}

impl NpcZone {
    /// port: Rust.Ai.Gen2.NpcZone.IsPointInside
    pub fn is_point_inside(&self, point: V3) -> bool {
        let e = self.bounds_size.map(|x| x * 0.5);
        let b = Bounds { center: pv(self.bounds_center), extents: pv(e) };
        let [x, y, z, w] = self.rotation;
        Obb::new(pv(self.position), pv(self.scale), quat(x, y, z, w), b).contains(pv(point))
    }
}

fn pv(p: V3) -> rsf_physics::Vec3 {
    v3(p[0], p[1], p[2])
}

/// port: Rust.Ai.Gen2.NpcZone.GetForPoint
/// Index into `zones` (the static list; destroyed ones already removed).
pub fn get_for_point(zones: &[NpcZone], point: V3, fall_back_to_nearest: bool) -> Option<usize> {
    if zones.is_empty() {
        return None;
    }
    if let Some(i) = zones.iter().position(|z| z.is_point_inside(point)) {
        return Some(i);
    }
    if !fall_back_to_nearest {
        return None;
    }
    let (mut best, mut result) = (f32::INFINITY, 0);
    for (i, z) in zones.iter().enumerate() {
        let d = math::distance(z.position, point);
        if d < best {
            best = d;
            result = i;
        }
    }
    Some(result)
}

/// `NpcZoneComponent`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ZoneComponent {
    /// port: Rust.Ai.Gen2.NpcZoneComponent.get_zone
    /// port: Rust.Ai.Gen2.NpcZoneComponent.set_zone
    pub zone: Option<usize>,
    pub has_abandoned_zone: bool,
}

impl ZoneComponent {
    /// port: Rust.Ai.Gen2.NpcZoneComponent.InitShared
    /// Server only; `center` = `CenterPoint()`.
    pub fn init_shared(&mut self, zones: &[NpcZone], center: V3) {
        self.zone = get_for_point(zones, center, false);
    }

    /// port: Rust.Ai.Gen2.NpcZoneComponent.AbandonZone
    pub fn abandon_zone(&mut self) {
        self.has_abandoned_zone = true;
    }

    /// port: Rust.Ai.Gen2.NpcZoneComponent.IsPointInsideZone
    pub fn is_point_inside_zone(&self, zones: &[NpcZone], point: V3) -> bool {
        match self.zone {
            None => true,
            Some(_) if self.has_abandoned_zone => true,
            Some(z) => zones[z].is_point_inside(point),
        }
    }

    /// port: Rust.Ai.Gen2.NpcZoneComponent.IsInSameZone
    /// `other_zone` = Some(its component's zone) when it has one; else `other_center` decides.
    pub fn is_in_same_zone(&self, zones: &[NpcZone], other_zone: Option<Option<usize>>, other_center: V3) -> bool {
        let Some(z) = self.zone else { return false };
        match other_zone {
            Some(oz) => oz == Some(z),
            None => get_for_point(zones, other_center, false) == Some(z),
        }
    }
}
