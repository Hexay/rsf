//! `SpawnHandler.Validate`: a population's candidate checked against its prefab's attributes
//! (truth spawnchecks.json) after its decor. `TerrainMeta.PlacementMap` is disabled after world
//! setup (`TerrainPlacementMap.PostSetup`), so `CheckPlacementMap` never blocks. TODO:
//! `EnvironmentVolumeCheck` (no EnvironmentVolumes here), `SpawnableBoundsBlocker` (trees'
//! BoundsCheck), `WaterSystem.Collision` ignore volumes, the safe-zone test, `CheckTopologyRadius`.

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, quat, v3};

use super::env::Env;
use crate::math::Vec3;
use crate::spawn::quat::{Quat, add};
use crate::spawn::{SpawnDecision, SpawnFilter, SpawnWorld};
use crate::truth::Prefabs;
use crate::truth::spawn_checks::{PointCheck, PrefabChecks, SpawnChecks, TerrainAnchor, TerrainFilter};
use crate::world::height::TERRAIN_Y;

/// `SpawnHandler.BoundsCheckMask`.
const BOUNDS_CHECK_MASK: i32 = 1_277_395_713;
/// `TerrainTopology.OCEAN | OCEANSIDE`.
const OCEAN_TOPOLOGY: i32 = 384;
const UP: Vec3 = Vec3 { x: 0.0, y: 1.0, z: 0.0 };

fn scaled(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new(a.x * b.x, a.y * b.y, a.z * b.z)
}

#[crate::probe::hit]
/// port: SpawnHandler.Validate
pub(super) fn validate(world: &World, checks: &SpawnChecks, filter: &SpawnFilter, d: &SpawnDecision, w: &Env) -> bool {
    let Some(info) = world.resource::<Prefabs>().get(d.prefab_id) else { return false };
    let decor: Vec<_> = info.components.decor.iter().filter_map(crate::spawn::decor::DecorComponent::from_json).collect();
    let seed = world.resource::<crate::world::WorldInfo>().seed;
    let one = Vec3::new(1.0, 1.0, 1.0);
    let (mut pos, rot, scale) = crate::spawn::decor::apply(&decor, d.position, d.rotation, one, seed, w);
    let none = PrefabChecks::default();
    let c = checks.get(d.prefab_id).unwrap_or(&none);
    c.filters.iter().all(|f| terrain_filter(f, w, add(pos, rot * scaled(f.pos, scale))))
        && c.water.iter().all(|p| water_check(w, point(p, pos, rot, scale)))
        && terrain_anchors(&c.anchors, w, filter, &mut pos, rot, scale)
        && c.terrain.iter().all(|p| terrain_check(p, w, filter, point(p, pos, rot, scale)))
        && bounds_check(info.bounds.as_ref(), w, pos, rot, scale)
}

/// A WaterCheck's / TerrainCheck's point: rotated only when its `Rotate` is set.
fn point(p: &PointCheck, pos: Vec3, rot: Quat, scale: Vec3) -> Vec3 {
    let v = scaled(p.pos, scale);
    add(pos, if p.rotate { rot * v } else { v })
}

#[crate::probe::hit]
/// port: TerrainFilter.Check (TerrainFilterEx.ApplyTerrainFilters has no global filter here)
fn terrain_filter(f: &TerrainFilter, w: &Env, at: Vec3) -> bool {
    let half = w.layers.size * 0.5;
    let out = at.x < -half || at.z < -half || at.x > -half + w.layers.size || at.z > -half + w.layers.size;
    if f.check_terrain_bounds && out {
        return false;
    }
    f.filter.factor_world(w.layers, at.x, at.z) > 0.0
}

#[crate::probe::hit]
/// port: WaterCheck.Check — `WaterLevel.GetWaterSurface(pos, waves: false, volumes: false)`.
fn water_check(w: &Env, at: Vec3) -> bool {
    at.y <= water_level(w, at)
}

#[crate::probe::hit]
/// port: WaterLevel.GetWaterLevel(pos, waves: false) — the water map, raised to the ocean at
/// rest over Ocean | Oceanside.
fn water_level(w: &Env, at: Vec3) -> f32 {
    let l = w.layers;
    let level = l.water.as_ref().map_or(TERRAIN_Y, |m| m.water_height(at.x, at.z));
    let ocean = l.topology.topology(l.normalize(at.x), l.normalize(at.z)) & OCEAN_TOPOLOGY != 0;
    if level < 0.0 && ocean { level.max(0.0) } else { level }
}

#[crate::probe::hit]
/// port: TerrainAnchorEx.ApplyTerrainAnchors, `TerrainAnchorMode.MinimizeMovement`.
fn terrain_anchors(anchors: &[TerrainAnchor], w: &Env, filter: &SpawnFilter, pos: &mut Vec3, rot: Quat, scale: Vec3) -> bool {
    if anchors.is_empty() {
        return true;
    }
    let (mut lower, mut upper) = (f32::MIN, f32::MAX);
    for a in anchors {
        let arm = rot * scaled(a.pos, scale);
        let at = add(*pos, arm);
        if filter.factor_world(w.layers, at.x, at.z) == 0.0 {
            return false;
        }
        let (min, max) = anchor_band(a, w, at, scale, rot);
        lower = lower.max((f64::from(min) - f64::from(arm.y)) as f32);
        upper = upper.min((f64::from(max) - f64::from(arm.y)) as f32);
        if upper < lower {
            return false;
        }
    }
    if upper > 1.0 && lower < 1.0 {
        lower = 1.0;
    }
    pos.y = if pos.y < lower { lower } else if pos.y > upper { upper } else { pos.y };
    true
}

#[crate::probe::hit]
/// port: TerrainAnchor.Apply — the heights it accepts (TODO: `Radius` > 0, none in the data).
fn anchor_band(a: &TerrainAnchor, w: &Env, at: Vec3, scale: Vec3, rot: Quat) -> (f32, f32) {
    let up = rot * UP;
    let dot = (up.x * UP.x + up.y * UP.y + up.z * UP.z).clamp(-1.0, 1.0);
    let tilt = (dot.acos() * 57.29578 / 90.0).clamp(0.0, 1.0);
    let slope = (1.0 + f64::from(a.slope_scale) * f64::from(tilt)) as f32;
    let extents = (f64::from(a.extents) * f64::from(scale.y) * f64::from(slope)) as f32;
    let offset = (f64::from(a.offset) * f64::from(scale.y) * f64::from(slope)) as f32;
    let h = f64::from(w.height(at.x, at.z));
    let (o, e) = (f64::from(offset), f64::from(extents));
    ((h - o - e) as f32, (h - o + e) as f32)
}

#[crate::probe::hit]
/// port: TerrainCheckEx.ApplyTerrainChecks' per-check body (global filter, then TerrainCheck.Check).
fn terrain_check(p: &PointCheck, w: &Env, filter: &SpawnFilter, at: Vec3) -> bool {
    if filter.factor_world(w.layers, at.x, at.z) == 0.0 {
        return false;
    }
    let h = w.height(at.x, at.z);
    !(at.y - p.extents > h) && !(at.y + p.extents < h)
}

#[crate::probe::hit]
/// port: BoundsCheckEx.ApplyBoundsChecks — rejects on a solid collider whose layer *index* ANDs
/// with the mask (vanilla's bug: the mask's bit 0 makes that every odd layer it queries).
fn bounds_check(bounds: Option<&rsf_physics::vanilla::Bounds>, w: &Env, pos: Vec3, rot: Quat, scale: Vec3) -> bool {
    let Some(b) = bounds else { return true };
    let query = 0x40000 | BOUNDS_CHECK_MASK;
    let reject = (0..32).filter(|&l| query >> l & 1 != 0 && l & BOUNDS_CHECK_MASK != 0).fold(0, |m, l| m | 1 << l);
    let center = add(pos, rot * scaled(Vec3::new(b.center.x, b.center.y, b.center.z), scale));
    let half = scaled(Vec3::new(b.extents.x, b.extents.y, b.extents.z), scale);
    let q = quat(rot.x, rot.y, rot.z, rot.w);
    let obb = rsf_physics::Obb { center: v3(center.x, center.y, center.z), rotation: q, half: v3(half.x, half.y, half.z) };
    let mut hits = Vec::new();
    w.phys.world.overlap(&rsf_physics::shape::Volume::Box(obb), &QueryFilter::mask(reject), &mut hits);
    if let Some(&h) = hits.first() {
        tracing::debug!("spawn: bounds reject at {pos:?}: {:?} {:?}", h, w.phys.world.describe(h));
    }
    hits.is_empty()
}
