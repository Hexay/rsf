//! `MetalDetectorSource` (MetalDetectorSource.cs): a buried cluster of sub-sources a metal
//! detector finds. Breadth pass: unwired; Unity `Random` draws and physics tests are closures,
//! engine calls are [`SourceEffect`]s.

use rsf_physics::{Vec3, v3};

use crate::math::unity::{add_v, scale_v, sqr_magnitude, sub_v};

/// `MetalDetectorSource.AttemptsPerSubSourceSpawn` / `MinDistanceBetweenSubSources` / `TimeoutDuration`.
pub const ATTEMPTS_PER_SUB_SOURCE_SPAWN: i32 = 5;
pub const MIN_DISTANCE_BETWEEN_SUB_SOURCES: f32 = 1.5;
pub const TIMEOUT_DURATION: f32 = 7200.0;
/// `placementMask` / `blockMask`.
pub const PLACEMENT_MASK: i32 = 8_388_608;
pub const BLOCK_MASK: i32 = 1_075_904_769;

/// The source's prefab and server fields.
#[derive(Debug, Clone, PartialEq)]
pub struct MetalSource {
    pub position: Vec3,
    pub min_sources: i32,
    pub max_sources: i32,
    pub spawn_radius_min: f32,
    pub spawn_radius_max: f32,
    pub spawn_radius_buffer: f32,
    pub spawn_radius: f32,
    pub spawn_locations: Vec<Vec3>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SourceEffect {
    LimitNetworking,
    /// `CancelInvoke(Timeout)` then `Invoke(Timeout, delay)`.
    ResetTimeout { delay: f32 },
    /// `Invoke(SpawnSources, delay)`.
    InvokeSpawnSources { delay: f32 },
    Kill,
    SendNetworkUpdate,
    SendNetworkUpdateImmediate,
    /// `FlagPrefab` at `pos` with yaw `Random.Range(0, 360)` (int), and `EffectPrefab` at pos + up·0.1.
    CreateFlag(Vec3),
}

/// The draws the source makes.
pub trait SourceRandom {
    fn range(&mut self, min: f32, max: f32) -> f32;
    fn range_int(&mut self, min: i32, max: i32) -> i32;
    /// `Random.insideUnitCircle`.
    fn inside_unit_circle(&mut self) -> (f32, f32);
}

/// The physics a source placement asks.
pub trait SourcePhysics {
    /// `Physics.Raycast(origin, down, 4, PLACEMENT_MASK)`'s hit point.
    fn raycast_down(&self, origin: Vec3) -> Option<Vec3>;
    /// `GamePhysics.LineOfSight(a, b, BLOCK_MASK)`.
    fn line_of_sight(&self, a: Vec3, b: Vec3) -> bool;
}

/// port: MetalDetectorSource.get_SpawnLocations
#[crate::probe::hit]
pub fn spawn_locations(s: &MetalSource) -> &[Vec3] {
    &s.spawn_locations
}

/// port: MetalDetectorSource.get_SpawnRadius
/// port: MetalDetectorSource.GetRadius
#[crate::probe::hit]
pub fn spawn_radius(s: &MetalSource) -> f32 {
    s.spawn_radius
}

/// port: MetalDetectorSource.set_SpawnRadius
#[crate::probe::hit]
pub fn set_spawn_radius(s: &mut MetalSource, v: f32) {
    s.spawn_radius = v;
}

/// port: MetalDetectorSource.ServerInit — after the base's; `server_count` = `ServerCount`.
#[crate::probe::hit]
pub fn server_init(s: &mut MetalSource, server_count: &mut i32, rng: &mut dyn SourceRandom) -> Vec<SourceEffect> {
    let mut out = vec![SourceEffect::LimitNetworking];
    *server_count += 1;
    s.spawn_radius = rng.range(s.spawn_radius_min, s.spawn_radius_max);
    out.push(reset_timeout(rng));
    out.push(SourceEffect::InvokeSpawnSources { delay: rng.range(0.1, 1.5) });
    out
}

/// port: MetalDetectorSource.DoServerDestroy — after the base's.
#[crate::probe::hit]
pub fn do_server_destroy(server_count: &mut i32) {
    *server_count -= 1;
}

/// port: MetalDetectorSource.ResetTimeout
#[crate::probe::hit]
pub fn reset_timeout(rng: &mut dyn SourceRandom) -> SourceEffect {
    SourceEffect::ResetTimeout { delay: (f64::from(TIMEOUT_DURATION) * f64::from(rng.range(0.8, 1.2))) as f32 }
}

/// port: MetalDetectorSource.Timeout
#[crate::probe::hit]
pub fn timeout() -> SourceEffect {
    SourceEffect::Kill
}

/// port: MetalDetectorSource.SpawnSources
#[crate::probe::hit]
pub fn spawn_sources(s: &mut MetalSource, rng: &mut dyn SourceRandom, phys: &dyn SourcePhysics) -> Vec<SourceEffect> {
    s.spawn_locations.clear();
    let num = rng.range_int(s.min_sources, s.max_sources);
    for _ in 0..num {
        try_spawn_source(s, rng, phys);
    }
    let mut out: Vec<SourceEffect> = kill_if_no_sources(s).into_iter().collect();
    out.push(SourceEffect::SendNetworkUpdate);
    out
}

/// port: MetalDetectorSource.TrySpawnSource — up to [`ATTEMPTS_PER_SUB_SOURCE_SPAWN`] draws.
#[crate::probe::hit]
pub fn try_spawn_source(s: &mut MetalSource, rng: &mut dyn SourceRandom, phys: &dyn SourcePhysics) {
    let mut num = 0;
    loop {
        let (x, y) = rng.inside_unit_circle();
        let r = s.spawn_radius - s.spawn_radius_buffer;
        let mut pos = add_v(s.position, scale_v(v3(x, 0.0, y), r));
        let ok = validate_source_position(s, &mut pos, phys);
        if ok {
            add_source(s, pos);
        }
        num += 1;
        if ok || num >= ATTEMPTS_PER_SUB_SOURCE_SPAWN {
            return;
        }
    }
}

/// port: MetalDetectorSource.ValidateSourcePosition — on the placement layer, clear of the other
/// sub-sources, open above and in sight of the source.
#[crate::probe::hit]
pub fn validate_source_position(s: &MetalSource, pos: &mut Vec3, phys: &dyn SourcePhysics) -> bool {
    let Some(point) = phys.raycast_down(add_v(*pos, v3(0.0, 1.0, 0.0))) else { return false };
    let min = (f64::from(MIN_DISTANCE_BETWEEN_SUB_SOURCES) * f64::from(MIN_DISTANCE_BETWEEN_SUB_SOURCES)) as f32;
    if s.spawn_locations.iter().any(|&l| sqr_magnitude(sub_v(point, l)) < min) {
        return false;
    }
    if !phys.line_of_sight(point, add_v(point, scale_v(v3(0.0, 1.0, 0.0), 4.0))) || !phys.line_of_sight(s.position, point) {
        return false;
    }
    *pos = point;
    true
}

/// port: MetalDetectorSource.KillIfNoSources
#[crate::probe::hit]
pub fn kill_if_no_sources(s: &MetalSource) -> Option<SourceEffect> {
    s.spawn_locations.is_empty().then_some(SourceEffect::Kill)
}

/// port: MetalDetectorSource.AddSource
#[crate::probe::hit]
pub fn add_source(s: &mut MetalSource, pos: Vec3) {
    s.spawn_locations.push(pos);
}

/// port: MetalDetectorSource.RemoveSource — `List.Remove`: the first equal (`Vector3.Equals`, exact) entry.
#[crate::probe::hit]
pub fn remove_source(s: &mut MetalSource, pos: Vec3) -> Option<SourceEffect> {
    if let Some(i) = s.spawn_locations.iter().position(|l| l.x.to_bits() == pos.x.to_bits() && l.y.to_bits() == pos.y.to_bits() && l.z.to_bits() == pos.z.to_bits()) {
        s.spawn_locations.remove(i);
    }
    kill_if_no_sources(s)
}

/// port: MetalDetectorSource.FindNearestSubSource
/// port: MetalDetectorSource.GetNearestPosition
#[crate::probe::hit]
pub fn find_nearest_sub_source(s: &MetalSource, scan: Vec3) -> Vec3 {
    let mut num = f32::INFINITY;
    let mut result = scan;
    for &l in &s.spawn_locations {
        let d = sqr_magnitude(sub_v(scan, l));
        if d < num {
            num = d;
            result = l;
        }
    }
    result
}

/// port: MetalDetectorSource.RemoveSweetSpotAndCreateFlag
/// port: MetalDetectorSource.Detected
/// — every spot within `max_range` (last to first).
#[crate::probe::hit]
pub fn remove_sweet_spot_and_create_flag(s: &mut MetalSource, position: Vec3, max_range: f32) -> Vec<SourceEffect> {
    let mut out = Vec::new();
    let r2 = (f64::from(max_range) * f64::from(max_range)) as f32;
    let mut i = s.spawn_locations.len();
    while i > 0 {
        i -= 1;
        let Some(&v) = s.spawn_locations.get(i) else { continue };
        if sqr_magnitude(sub_v(position, v)) <= r2 {
            out.extend(remove_source(s, v));
            out.push(SourceEffect::CreateFlag(v));
        }
    }
    if out.iter().any(|e| matches!(e, SourceEffect::CreateFlag(_))) {
        out.push(SourceEffect::SendNetworkUpdateImmediate);
    }
    out
}

/// port: MetalDetectorSource.VerifySweetSpotPosition
/// port: MetalDetectorSource.VerifyScanPosition
/// — the spot within 0.5 m of `pos`, for a player within 2 m (`spotPos` defaults to `player_pos`).
#[crate::probe::hit]
pub fn verify_sweet_spot_position(s: &MetalSource, player_pos: Vec3, pos: Vec3) -> (bool, Vec3) {
    if sqr_magnitude(sub_v(player_pos, pos)) >= 4.0 {
        return (false, player_pos);
    }
    match s.spawn_locations.iter().find(|&&l| sqr_magnitude(sub_v(pos, l)) <= 0.25) {
        Some(&l) => (true, l),
        None => (false, player_pos),
    }
}

/// port: MetalDetectorSource.IsValidSource
#[crate::probe::hit]
pub fn is_valid_source() -> bool {
    true
}
