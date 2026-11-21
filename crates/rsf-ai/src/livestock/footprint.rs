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

// TODO(exact): Env → rsf_server::math::unity (no Vector3 operator* port; per-component f32 assumed)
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

/// An animal's pose and local `bounds` (center, extents).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RestBody {
    pub position: V3,
    pub forward: V3,
    pub bounds_center: V3,
    pub bounds_extents: V3,
}

/// What resting footprints read of an animal (by net id) and its `RustNavMeshAgent`.
pub trait RestEnv: super::herd::HerdEnv {
    fn rest_body(&mut self, id: u64) -> RestBody;
    /// `RestingAgent`: None = no agent; Some(None) = `!hasPath`; else (`destinationWS`,
    /// `currentStoppingDistance`).
    fn rest_agent(&mut self, id: u64) -> Option<Option<(V3, f32)>>;
    /// `agent.RestingDistance(stoppingDistance)` (rsf-ai `agent`), the animal having an agent.
    fn resting_distance(&mut self, id: u64, stopping_distance: f32) -> f32;
}

/// port: Rust.Ai.Gen2.LivestockFootprint.Of(BaseEntity)
pub fn of(b: &RestBody) -> Footprint {
    Footprint::of_at(b.bounds_center, b.bounds_extents, b.position, b.forward)
}

/// port: Rust.Ai.Gen2.LivestockAnimal.get_RestingAgent — whether the animal has one.
pub fn has_resting_agent(env: &mut impl RestEnv, id: u64) -> bool {
    env.rest_agent(id).is_some()
}

/// port: Rust.Ai.Gen2.LivestockAnimal.RestingFootprint
pub fn resting_footprint(env: &mut impl RestEnv, id: u64) -> Footprint {
    match env.rest_agent(id) {
        Some(Some((dest, stop))) => resting_footprint_for(env, id, dest, stop),
        _ => of(&env.rest_body(id)),
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimal.RestingFootprintFor
pub fn resting_footprint_for(env: &mut impl RestEnv, id: u64, destination: V3, stopping_distance: f32) -> Footprint {
    let b = env.rest_body(id);
    let v = with_y0(math::sub(destination, b.position));
    let mag = math::magnitude(v);
    let n = if env.rest_agent(id).is_some() { env.resting_distance(id, stopping_distance) } else { stopping_distance };
    if mag <= n {
        return of(&b);
    }
    let at = math::sub(destination, scale(v, (f64::from(n) / f64::from(mag)) as f32));
    Footprint::of_at(b.bounds_center, b.bounds_extents, at, v)
}

/// port: Rust.Ai.Gen2.LivestockAnimal.GatherRestingFootprints
pub fn gather_resting_footprints(env: &mut impl RestEnv, around: V3, out: &mut Vec<Footprint>) {
    let own = env.own_id();
    for m in env.brains_in_sphere(around, 30.0) {
        if m.id != own && !m.dead {
            out.push(resting_footprint(env, m.id));
        }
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
