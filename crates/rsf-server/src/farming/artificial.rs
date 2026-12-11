//! A growable's artificial light (ceiling lights that are on) and artificial temperature
//! (`GrowableHeatSource`s: truth plants.json `heatSources`). Both read the On flag only: power
//! itself is the IO layer's.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use crate::entity::{Networkable, Transform};

const CEILING_LIGHT: &str = "assets/prefabs/deployable/ceiling light/ceilinglight.deployed.prefab";

/// A prefab's `GrowableHeatSource`.
#[derive(Debug, Clone)]
pub struct HeatSource {
    pub heat_amount: f32,
    pub falloff: Vec<[f32; 4]>,
    /// The component's position in the entity's frame.
    pub offset: Vec3,
}

/// Prefab id → heat source, and the ceiling light's prefab id.
#[derive(Resource, Debug, Clone, Default)]
pub struct Artificial {
    pub heat: HashMap<u32, HeatSource>,
    pub ceiling_light: Option<u32>,
}

/// Reads `heatSources` from plants.json (an older dump without it: no heat sources).
pub fn load(world: &mut World, plants: &serde_json::Value) {
    let prefabs = world.resource::<crate::truth::Prefabs>();
    let f = |v: &serde_json::Value| v.as_f64().unwrap_or(0.0) as f32;
    let mut a = Artificial { ceiling_light: prefabs.id_of(CEILING_LIGHT), ..Default::default() };
    for (path, h) in plants["heatSources"].as_object().into_iter().flatten() {
        let Some(id) = prefabs.id_of(path) else { continue };
        let falloff = h["falloff"].as_array().into_iter().flatten().map(|k| [f(&k[0]), f(&k[1]), f(&k[2]), f(&k[3])]).collect();
        let o = &h["offset"];
        a.heat.insert(id, HeatSource { heat_amount: f(&h["heatAmount"]), falloff, offset: v3(f(&o[0]), f(&o[1]), f(&o[2])) });
    }
    world.insert_resource(a);
}

/// CeilingLight.RefreshGrowables' `Vis.Entities` (growables' layer, `server.ceilinglightgrowablerange`
/// around the light lowered by `server.ceilinglightheightoffset`), then rsf-farm's refresh.
pub fn ceiling_light_refresh(world: &mut World, light: Entity) {
    let Some(p) = world.get::<Transform>(light).map(|t| Vec3::from(t.position)) else { return };
    let center = p - v3(0.0, convar(world, "server.ceilinglightheightoffset", 3.0), 0.0);
    let range = convar(world, "server.ceilinglightgrowablerange", 3.0);
    let phys = world.resource::<crate::physics::Physics>().clone();
    let found: Vec<u64> = crate::building::vis::entities(world, &phys, center, range, 524_288)
        .into_iter()
        .filter_map(|e| super::net_id(world, e))
        .collect();
    if !found.is_empty() {
        super::with_farm(world, |fm, env| rsf_farm::planter::ceiling_light_refresh(fm, env, &found));
    }
}

fn convar(world: &World, name: &str, default: f32) -> f32 {
    world.get_resource::<crate::conn::convars::ConsoleVars>().and_then(|v| v.get(name)).and_then(|v| v.parse().ok()).unwrap_or(default)
}

fn on(world: &World, e: Entity) -> bool {
    crate::base::flags::has(world, e, crate::base::flags::ON)
}

/// port: GrowableEntity.CalculateArtificialLightExposure(Transform) — 1 when a ceiling light that is on has
/// its world bounds (`SqrDistance`: `ClosestPoint`) within `server.ceilinglightgrowablerange`; no
/// line of sight.
#[crate::probe::hit]
pub fn light(world: &World, at: Vec3) -> f32 {
    let Some(prefab) = world.get_resource::<Artificial>().and_then(|a| a.ceiling_light) else { return 0.0 };
    let range = convar(world, "server.ceilinglightgrowablerange", 3.0);
    let lit = world.iter_entities().any(|r| {
        r.get::<Networkable>().is_some_and(|n| n.prefab_id == prefab)
            && rsf_physics::vanilla::sqr_magnitude_managed(crate::entity::bounds::closest_point(world, r.id(), at) - at)
                <= (f64::from(range) * f64::from(range)) as f32
            && on(world, r.id())
    });
    if lit { 1.0 } else { 0.0 }
}

/// port: GrowableEntity.CalculateArtificialTemperature(Transform) — the most heat of any source in
/// `server.artificialtemperaturegrowablerange` (`GrowableHeatSource.ApplyHeat`: on, by falloff).
#[crate::probe::hit]
pub fn temperature(world: &World, at: Vec3) -> f32 {
    let Some(a) = world.get_resource::<Artificial>().filter(|a| !a.heat.is_empty()) else { return 0.0 };
    let range = convar(world, "server.artificialtemperaturegrowablerange", 4.0);
    let mut best = 0f32;
    for r in world.iter_entities() {
        let (Some(n), Some(t)) = (r.get::<Networkable>(), r.get::<Transform>()) else { continue };
        let Some(h) = a.heat.get(&n.prefab_id) else { continue };
        let pos = Vec3::from(t.position);
        if crate::math::unity::distance_v(pos, at) > range || !on(world, r.id()) {
            continue;
        }
        let src = pos + crate::entity::bounds::rotation_of(world, r.id()).rotate(h.offset);
        // TODO(exact): GrowableHeatSource's falloff distance not found in the decomp; f32 here, Mono may be Vector3.Distance (wide).
        let d = (at - src).length();
        best = best.max(h.heat_amount * crate::math::curve::evaluate(&h.falloff, d / range));
    }
    best
}
