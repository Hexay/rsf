//! `LivestockFootprint`: an animal's flat bounds rectangle, for spacing resting spots.

use crate::math::{self, V3};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Footprint {
    pub centre: V3,
    pub right: V3,
    pub forward: V3,
    pub extents: [f32; 2],
}

fn with_y0(v: V3) -> V3 {
    [v[0], 0.0, v[2]]
}

fn scale(v: V3, s: f32) -> V3 {
    [v[0] * s, v[1] * s, v[2] * s]
}

/// `Vector3.sqrMagnitude`.
pub fn sqr_magnitude(v: V3) -> f32 {
    math::dot(v, v)
}

impl Footprint {
    /// `LivestockFootprint(centre, forward, extents)`.
    pub fn new(centre: V3, forward: V3, extents: [f32; 2]) -> Self {
        let f = with_y0(forward);
        let forward = if sqr_magnitude(f) > 0.0001 { math::normalized(f) } else { [0.0, 0.0, 1.0] };
        Self { right: [forward[2], 0.0, -forward[0]], forward, centre: with_y0(centre), extents }
    }

    /// port: Rust.Ai.Gen2.LivestockFootprint.Of(BaseEntity,Vector3,Vector3) — `bounds` = the
    /// entity's local `bounds` (center, extents).
    pub fn of_at(bounds_center: V3, bounds_extents: V3, position: V3, forward: V3) -> Self {
        let f = Self::new(position, forward, [0.0, 0.0]);
        let c = math::add(math::add(position, scale(f.right, bounds_center[0])), scale(f.forward, bounds_center[2]));
        Self::new(c, forward, [bounds_extents[0], bounds_extents[2]])
    }

    /// port: Rust.Ai.Gen2.LivestockFootprint.Penetration
    pub fn penetration(a: &Self, b: &Self) -> f32 {
        let off = math::sub(b.centre, a.centre);
        Self::overlap(a.right, off, a, b)
            .min(Self::overlap(a.forward, off, a, b))
            .min(Self::overlap(b.right, off, a, b))
            .min(Self::overlap(b.forward, off, a, b))
    }

    /// port: Rust.Ai.Gen2.LivestockFootprint.Overlap
    fn overlap(axis: V3, offset: V3, a: &Self, b: &Self) -> f32 {
        (f64::from(a.reach(axis)) + f64::from(b.reach(axis)) - f64::from(math::dot(offset, axis).abs())) as f32
    }

    /// port: Rust.Ai.Gen2.LivestockFootprint.Reach
    fn reach(&self, axis: V3) -> f32 {
        let x = f64::from(self.extents[0]) * f64::from(math::dot(self.right, axis).abs());
        (x + f64::from(self.extents[1]) * f64::from(math::dot(self.forward, axis).abs())) as f32
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimal.ClearanceOf
pub fn clearance_of(footprints: &[Footprint], footprint: &Footprint) -> f32 {
    let mut n = f32::MAX;
    for f in footprints {
        n = n.min(-Footprint::penetration(footprint, f));
    }
    n
}

/// port: Rust.Ai.Gen2.LivestockAnimal.IsClear
pub fn is_clear(clearance: f32) -> bool {
    clearance >= 0.25
}
