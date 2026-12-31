//! port: Buoyancy.Cycle for the boats and subs PhysX holds — `DoCycleBatched`'s mainland batch
//! (`BuoyancyFixedUpdateBatched`, `UpdateSubmergedState`), after the vehicles' FixedUpdate and before
//! the step, as `ServerMgr.FixedUpdate` orders them. A Low priority one (`kayak::low_priority_check`) is only
//! lifted to the surface. Water: `world::water_points`, then `WaterVolumeBurst`
//! (`world::water_volumes`).
//! TODO(exact): the deep-sea batch, `WaterSystem.Collision.GetIgnore`, the deep-water raycasts; vanilla's instance list holds
//! every Buoyancy (in-water boats, items), which `terrainHeight[i]` below reads across.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};
use rsf_unity::unity::transform;

use super::Scene;
use super::buoyancy_defs::{self, Def};
use super::buoyancy_start::Held;
use crate::world::ocean_waves::Waves;
use crate::world::water_level_port::WaterInfo;
use crate::world::water_volumes::{self, Volume};

/// One instance's inputs, gathered before the batch.
struct Instance {
    e: Entity,
    id: u32,
    def: std::sync::Arc<Def>,
    /// Points in world space (`FillPointData`).
    points: Vec<Vec3>,
    /// `rigidBody.worldCenterOfMass` (native 0xda5fe0: getGlobalPose and getCMassLocalPose, `rotate_native`) and mass.
    com: Vec3,
    mass: f32,
    /// Its rotation if Low priority: its one point is then its own position.
    low: Option<rsf_physics::Quat>,
}

pub(super) fn cycle(world: &mut World, time: f32) {
    buoyancy_defs::forget_gone(world);
    let instances = gather(world);
    run(world, &instances, time, true);
}

/// `DoCycle(forced: true)` of `e`, its Buoyancy disabled or not: `BuoyancyFixedUpdate`, unbatched.
pub(super) fn forced(world: &mut World, e: Entity) {
    let time = crate::determinism::start::time(world);
    let held = super::buoyancy_start::held(world).into_iter().find(|h| h.0 == e);
    let instance = held.and_then(|h| Some(instance(world.get_non_send::<Scene>()?, h)));
    run(world, instance.as_slice(), time, false);
}

fn run(world: &mut World, instances: &[Instance], time: f32, batched: bool) {
    if instances.is_empty() {
        return;
    }
    let vols = water_volumes::collect(world);
    let infos = water_infos(world, instances, &vols, batched);
    let mut at = 0;
    for inst in instances {
        let n = inst.points.len();
        match inst.low {
            Some(q) => lift(world, inst, q, &infos[at]),
            None => apply(world, inst, &infos[at..at + n], time),
        }
        at += n;
    }
}

/// `rigidBody.position` of a Low priority body under water: up to the surface.
fn lift(world: &mut World, inst: &Instance, q: rsf_physics::Quat, info: &WaterInfo) {
    let p = inst.points[0];
    if p.y < info.surface_level
        && let Some(mut s) = world.get_non_send_mut::<Scene>()
    {
        s.world.set_body_pose(inst.id, [p.x, info.surface_level, p.z, q.x, q.y, q.z, q.w], true);
    }
}

/// `Matrix4x4.MultiplyPoint3x4` as Burst compiles it in `FillPointData` (single precision).
fn multiply_point(m: &[[f32; 4]; 4], p: Vec3) -> Vec3 {
    let r = |r: &[f32; 4]| r[0] * p.x + r[1] * p.y + r[2] * p.z + r[3];
    v3(r(&m[0]), r(&m[1]), r(&m[2]))
}

/// The held boats with a running Buoyancy, their points placed (`FillPointData`).
fn gather(world: &mut World) -> Vec<Instance> {
    let held = super::buoyancy_start::held(world);
    let Some(s) = world.get_non_send::<Scene>() else { return Vec::new() };
    // buoyancyScale 0 or a disabled Buoyancy (`buoyancy::sleep`): DoCycle returns at once
    let runs = |e: Entity| s.buoyancy.get(&e).is_some_and(|b| b.scale != 0.0) && !super::buoyancy::disabled(s, e);
    held.into_iter().filter(|h| runs(h.0)).map(|h| instance(s, h)).collect()
}

fn instance(s: &Scene, (e, id, def, rb): Held) -> Instance {
    let st = s.world.state(id);
    let q = rsf_physics::quat(st.q[0], st.q[1], st.q[2], st.q[3]);
    let p = v3(st.p[0], st.p[1], st.p[2]);
    // `transform.localToWorldMatrix`: the pose PhysX wrote back, rotation renormalised as the Transform stores it
    let mut chain = vec![transform::Local { position: p, rotation: transform::store(q), scale: Vec3::ONE }];
    chain.extend(&def.nodes);
    let m = rsf_unity::unity::matrix::trs(transform::world_position(&chain), transform::world_rotation(&chain), Vec3::ONE);
    let low = s.low_priority.contains(&e).then_some(q);
    let points = if low.is_some() { vec![p] } else { def.points.iter().map(|pt| multiply_point(&m, pt.root_to_point)).collect() };
    let c = s.world.mass_frame(id).com_pose;
    let com = rsf_physics::rigid::BodyFrame { q, p, com: v3(c[0], c[1], c[2]) }.world_com();
    Instance { e, id, def, points, com, mass: rb.mass, low }
}

/// port: WaterLevelBurst.GetBuoyancyWaterInfoBatched — every point of every instance in one batch.
#[crate::probe::hit]
fn water_infos(world: &World, instances: &[Instance], vols: &[Volume], batched: bool) -> Vec<WaterInfo> {
    let all: Vec<Vec3> = instances.iter().flat_map(|i| i.points.iter().copied()).collect();
    // Gotcha: the batch makes a Low one's Vector2 of its Vector3 (`allPositions2D = transform.position`): the wave at x and height
    // TODO(exact): and leaves its `allUVPositions` as an earlier step's (terrain and shore; ours: its own)
    let crests = instances.iter().flat_map(|i| i.points.iter().map(|p| (*p, [p.x, if batched && i.low.is_some() { p.y } else { p.z }])));
    let waves = if batched { Waves::FixedStep } else { Waves::Update };
    let water = crate::world::water_points::sample_waves_at(world, &crests.collect::<Vec<_>>(), waves);
    let mut out = vec![WaterInfo::default(); all.len()];
    let mut start = 0;
    for (i, inst) in instances.iter().enumerate() {
        // Gotcha: vanilla indexes the terrain heights by instance, not point (`pointTerrainHeightNativeArray[i]`).
        let th = water.get(i).map_or(0.0, |w| w.terrain);
        for j in start..start + inst.points.len() {
            let (p, wh) = (all[j], water[j].water);
            if p.y > wh
                && let Some(info) = water_volumes::test(vols, p)
            {
                out[j] = info;
                continue;
            }
            if p.y < th - 1.0
                && let Some(info) = water_volumes::test(vols, p)
            {
                out[j] = info;
                continue;
            }
            // the `(...) && waterIgnoreStates[j]` invalid branch never fires: no WaterSystem.Collision
            // ignore volumes are modelled, nor the deep-water raycasts
            out[j] = WaterInfo {
                is_valid: true,
                current_depth: (wh - p.y).max(0.0),
                overall_depth: (wh - th).max(0.0),
                surface_level: wh,
                terrain_height: th,
                topology: water[j].topology,
                ..WaterInfo::default()
            };
        }
        start += inst.points.len();
    }
    out
}

/// port: BuoyancyForceAccumulationBurst.Compute for one instance, then the batch's apply loop:
/// splash effects, `AddForce` / `AddTorque`, `submergedFraction`, the water timers and
/// `UpdateSubmergedState`'s underwater drag.
#[crate::probe::hit]
fn apply(world: &mut World, inst: &Instance, infos: &[WaterInfo], time: f32) {
    let def = &*inst.def;
    let Some(st) = world.get_non_send::<Scene>().and_then(|s| s.buoyancy.get(&inst.e).cloned()) else { return };
    let was_submerged = st.submerged > 0.0;
    let in_water = st.submerged > def.required_submerged_fraction;
    let (mut force, mut torque, mut submerged) = (Vec3::ZERO, Vec3::ZERO, 0usize);
    for (k, (pt, info)) in def.points.iter().zip(infos).enumerate() {
        let p = inst.points[k];
        if !info.is_valid {
            continue;
        }
        let surface = info.surface_level;
        let mut depth = info.current_depth;
        if def.waves_effect < 1.0 {
            // math.lerp(a, b, t) = a + t * (b - a)
            depth += def.waves_effect * ((surface - p.y) - depth);
        }
        if p.y >= surface {
            continue;
        }
        submerged += 1;
        // math.saturate(math.unlerp(0, size, depth))
        let t = ((depth - 0.0) / (pt.size - 0.0)).clamp(0.0, 1.0);
        let wave = 1.0 + rsf_unity::perlin::perlin_noise(st.random_offset[k] + time * pt.wave_frequency, 0.0) * pt.wave_scale;
        let mut f = pt.force * st.scale;
        if def.scale_force_with_mass {
            f *= inst.mass;
        }
        let [x, z] = flow(world, def, p, info).map_or([0.0; 2], |(dir, k)| dir.map(|d| d * (f * 0.025 * k * def.flow_movement_scale)));
        let fv = v3(x, wave * t * f, z);
        force = force + fv;
        torque = torque + (p - inst.com).cross(fv);
    }
    let was_points = splashes(world, inst, infos, &st.was_submerged);
    if let Some(n) = world.get::<crate::entity::Networkable>(inst.e) {
        tracing::debug!(target: "physx_trace", "buoy uid {} t {time} n {submerged} scale {} f {:?} tq {:?}", n.id.0, st.scale, force, torque);
    }
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    // every submerged point pushes up, so a zero force means a zero torque: one call stands for both
    if force.length_squared() > 0.0 {
        s.world.add_force_torque(inst.id, [force.x, force.y, force.z], [torque.x, torque.y, torque.z], 0);
    }
    let Some(b) = s.buoyancy.get_mut(&inst.e) else { return };
    b.was_submerged = was_points;
    if !def.points.is_empty() {
        b.submerged = submerged as f32 / def.points.len() as f32;
    }
    // Gotcha: the timers read InWater from before this step's submergedFraction
    if in_water {
        (b.time_in_water, b.time_out_of_water) = (b.time_in_water + crate::item_physics::FIXED_DT, 0.0);
    } else {
        (b.time_out_of_water, b.time_in_water) = (b.time_out_of_water + crate::item_physics::FIXED_DT, 0.0);
    }
    let now_submerged = b.submerged > 0.0;
    if now_submerged != was_submerged && def.use_underwater_drag {
        buoyancy_defs::underwater_drag(&mut s, inst.e, inst.id, now_submerged, def.underwater_drag);
    }
}

/// Natural water within 60 m of the shore pushes along its flow: the direction at `p` and the shore's share. None off a
/// lake, in a water volume, or without the shore maps.
/// TODO(exact): Burst's own `math.pow` (libm here).
fn flow(world: &World, def: &Def, p: Vec3, info: &WaterInfo) -> Option<([f32; 2], f32)> {
    if info.artifical_water || def.flow_force_disabled || info.topology & 0x10000 != 0 {
        return None;
    }
    let shore = world.get_resource::<crate::vehicle::shore_drift::ShoreMap>()?.0.mainland.coarse_distance([p.x, p.y, p.z]).abs();
    // math.saturate(math.unlerp(60, 0, x))
    let near = ((shore - 60.0) / (0.0 - 60.0)).clamp(0.0, 1.0);
    if near <= 1E-06 {
        return None;
    }
    Some((crate::world::water_flow::direction(world, p)?, near.powf(0.5)))
}

/// The apply loop's splash: a point crossing the surface faster than 1 m/s runs the water impact
/// at a jittered spot (two `Random.Range` draws, x then z). Returns each point's new
/// `wasSubmergedLastFrame`.
fn splashes(world: &mut World, inst: &Instance, infos: &[WaterInfo], was: &[bool]) -> Vec<bool> {
    let mut now = Vec::with_capacity(was.len());
    for (k, pt) in inst.def.points.iter().enumerate() {
        let p = inst.points[k];
        let under = infos[k].is_valid && p.y < infos[k].surface_level;
        if pt.splash && under != was[k] && inst.def.do_effects && point_speed(world, inst, pt.local) > 1.0 {
            let mut draw = || crate::rand::shared::isolated_or_recorded_range(world, "Buoyancy", "Buoyancy.BuoyancyFixedUpdateBatched", -0.25, 0.25);
            let (x, z) = (draw(), draw());
            let path = inst.def.water_impact.as_deref().unwrap_or(buoyancy_defs::DEFAULT_WATER_IMPACT);
            crate::combat::effects::run_at(world, path, p + v3(x, 0.0, z), v3(0.0, 1.0, 0.0), 0);
        }
        now.push(under);
    }
    now
}

/// `rigidBody.GetRelativePointVelocity(localPosition)`'s magnitude: the velocity at the body-frame
/// point (vanilla passes the point's parent-local position).
fn point_speed(world: &World, inst: &Instance, local: Vec3) -> f32 {
    let Some(s) = world.get_non_send::<Scene>().map(|s| s.world.state(inst.id)) else { return 0.0 };
    let q = rsf_physics::quat(s.q[0], s.q[1], s.q[2], s.q[3]);
    let at = rsf_physics::math::physx::rotate(q, local) + v3(s.p[0], s.p[1], s.p[2]);
    (v3(s.v[0], s.v[1], s.v[2]) + v3(s.w[0], s.w[1], s.w[2]).cross(at - inst.com)).length()
}
