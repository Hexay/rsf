//! port: Buoyancy.Cycle for the boats and subs PhysX holds — `DoCycleBatched`'s mainland batch
//! (`BuoyancyFixedUpdateBatched`, `UpdateSubmergedState`), after the vehicles' FixedUpdate and before
//! the step, as `ServerMgr.FixedUpdate` orders them. Every instance is High priority (only kayaks and
//! inflatables call `LowPriorityCheck`). Water: the water map and the ocean's waves (`ocean_waves`)
//! over Ocean | Oceanside topology, then `WaterVolumeBurst` (`water_volumes`).
//! TODO(exact): shore flow, the deep-sea
//! batch, `WaterSystem.Collision.GetIgnore`, the deep-water raycasts; vanilla's instance list holds
//! every Buoyancy (in-water boats, items), which `terrainHeight[i]` below reads across.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::Scene;
use super::buoyancy_defs::{self, Def};
use super::water_volumes::{self, Volume};
use crate::world::water_level_port::WaterInfo;

/// One instance's inputs, gathered before the batch.
struct Instance {
    e: Entity,
    id: u32,
    def: &'static Def,
    /// Points in world space (`FillPointData`).
    points: Vec<Vec3>,
    /// `rigidBody.worldCenterOfMass` (native 0xda5fe0: getGlobalPose and getCMassLocalPose, `rotate_native`) and mass.
    com: Vec3,
    mass: f32,
}

/// Ocean | Oceanside: where `GetHeightArray` takes the ocean (`384`).
const OCEAN_TOPOLOGY: i32 = 384;

pub(super) fn cycle(world: &mut World, time: f32) {
    buoyancy_defs::forget_gone(world);
    let instances = gather(world);
    if instances.is_empty() {
        return;
    }
    let vols = water_volumes::collect(world);
    let infos = water_infos(world, &instances, &vols);
    let mut at = 0;
    for inst in &instances {
        let n = inst.points.len();
        apply(world, inst, &infos[at..at + n], time);
        at += n;
    }
}

/// `Matrix4x4.MultiplyPoint3x4` as Burst compiles it in `FillPointData` (single precision).
fn multiply_point(m: &[[f32; 4]; 4], p: Vec3) -> Vec3 {
    let r = |r: &[f32; 4]| r[0] * p.x + r[1] * p.y + r[2] * p.z + r[3];
    v3(r(&m[0]), r(&m[1]), r(&m[2]))
}

/// The held boats with a running Buoyancy, their points placed (`FillPointData`).
fn gather(world: &mut World) -> Vec<Instance> {
    let mut out = Vec::new();
    for (e, id, def, rb) in buoyancy_defs::held(world) {
        let Some(s) = world.get_non_send::<Scene>() else { break };
        // buoyancyScale 0 or a disabled Buoyancy (`buoyancy::sleep`): DoCycle returns at once
        if s.buoyancy.get(&e).is_none_or(|b| b.scale == 0.0) || super::buoyancy::disabled(s, e) {
            continue;
        }
        let st = s.world.state(id);
        let q = rsf_physics::quat(st.q[0], st.q[1], st.q[2], st.q[3]);
        let p = v3(st.p[0], st.p[1], st.p[2]);
        // `transform.localToWorldMatrix`: the pose PhysX wrote back, rotation renormalised as the Transform stores it
        let m = rsf_unity::unity::matrix::trs(p, crate::math::unity::transform::store(q), Vec3::ONE);
        let points = def.points.iter().map(|pt| multiply_point(&m, pt.root_to_point)).collect();
        let c = s.world.mass_frame(id).com_pose;
        let com = rsf_physics::rigid::BodyFrame { q, p, com: v3(c[0], c[1], c[2]) }.world_com();
        out.push(Instance { e, id, def, points, com, mass: rb.mass });
    }
    out
}

/// port: WaterSystem.GetHeightArray(ref NativeArray,ref NativeArray,ref NativeArray,ref NativeArray,ref NativeArray,bool)
/// port: WaterLevelBurst.GetBuoyancyWaterInfoBatched
/// Both over every point of every instance in one batch.
#[crate::probe::hit]
fn water_infos(world: &World, instances: &[Instance], vols: &[Volume]) -> Vec<WaterInfo> {
    let heights = crate::world::terrain_meta_maps::height_map(world);
    let water = crate::world::terrain_meta_maps::water_map(world);
    let topo = crate::world::terrain_meta_maps::topology_map(world);
    let all: Vec<Vec3> = instances.iter().flat_map(|i| i.points.iter().copied()).collect();
    // FillPointData's uv: (p - TerrainMeta.Position) * OneOverSize
    let meta = crate::world::terrain_meta_port::TerrainMeta::of(world);
    let uv = |p: &Vec3| {
        meta.as_ref().map_or((0.0, 0.0), |m| {
            let (o, s) = (crate::world::terrain_meta_port::position(m), crate::world::terrain_meta_port::one_over_size(m));
            ((p.x - o.x) * s.x, (p.z - o.z) * s.z)
        })
    };
    let terrain: Vec<f32> = all
        .iter()
        .map(|p| {
            let (u, v) = uv(p);
            heights.map_or(0.0, |h| h.height_from_uv(u, v))
        })
        .collect();
    let topology: Vec<i32> = all
        .iter()
        .map(|p| {
            let (u, v) = uv(p);
            topo.map_or(0, |t| t.topology(u, v))
        })
        .collect();
    let (waves, max_level) = wave_heights(world, &all, &terrain);
    let water_h: Vec<f32> = all
        .iter()
        .zip(&topology)
        .enumerate()
        .map(|(j, (p, &t))| {
            let (u, v) = uv(p);
            let h = water.map_or(0.0, |w| w.water_height_fast(u, v));
            let ocean = rsf_physics::water::OCEAN_LEVEL;
            if h < ocean + max_level && t & OCEAN_TOPOLOGY != 0 { h.max(waves[j] + ocean) } else { h }
        })
        .collect();
    let mut out = vec![WaterInfo::default(); all.len()];
    let mut start = 0;
    for (i, inst) in instances.iter().enumerate() {
        // Gotcha: vanilla indexes the terrain heights by instance, not point (`pointTerrainHeightNativeArray[i]`).
        let th = terrain.get(i).copied().unwrap_or(0.0);
        for j in start..start + inst.points.len() {
            let (p, wh) = (all[j], water_h[j]);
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
                topology: topology[j],
                ..WaterInfo::default()
            };
        }
        start += inst.points.len();
    }
    out
}

/// `GetHeightArray_Native`'s ocean part per point: `OceanSimulation.GetHeightBatch` (the wave times
/// `GetHeightAttenuation` of the mainland shore distance and terrain height) and `MaxLevel()`; a calm
/// sea (0, 0) without the ocean dump or weather. Without a shore map `hasTerrainTexturing` reads
/// false: shore 0, no waves.
fn wave_heights(world: &World, all: &[Vec3], terrain: &[f32]) -> (Vec<f32>, f32) {
    let calm = || (vec![0.0; all.len()], 0.0);
    let Some(ocean) = super::ocean_waves::of(world) else { return calm() };
    let Some(pick) = super::ocean_waves::pick(world, ocean) else { return calm() };
    let shore = world.get_resource::<crate::vehicle::shore_drift::ShoreMap>();
    let heights = all
        .iter()
        .zip(terrain)
        .map(|(p, &th)| {
            let d = shore.map_or(0.0, |s| s.0.mainland.coarse_distance([p.x, p.y, p.z]));
            ocean.height_raw(&pick, p.x, p.z) * ocean.attenuation(d, th)
        })
        .collect();
    (heights, ocean.max_level(&pick))
}

/// port: BuoyancyForceAccumulationBurst.Compute for one instance, then the batch's apply loop:
/// splash effects, `AddForce` / `AddTorque`, `submergedFraction`, the water timers and
/// `UpdateSubmergedState`'s underwater drag.
#[crate::probe::hit]
fn apply(world: &mut World, inst: &Instance, infos: &[WaterInfo], time: f32) {
    let def = inst.def;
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
        // TODO(exact): natural water's flow force (shore distance, WaterFlowMap)
        let fv = v3(0.0, wave * t * f, 0.0);
        force = force + fv;
        torque = torque + (p - inst.com).cross(fv);
    }
    let was_points = splashes(world, inst, infos, &st.was_submerged);
    if let Some(n) = world.get::<crate::entity::Networkable>(inst.e) {
        tracing::debug!(target: "physx_trace", "buoy uid {} t {time} n {submerged} scale {} f {:?} tq {:?}", n.id.0, st.scale, force, torque);
    }
    let Some(mut s) = world.get_non_send_mut::<Scene>() else { return };
    // forces only push up, so a zero force means a zero torque: one call stands for both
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

/// The apply loop's splash: a point crossing the surface faster than 1 m/s runs the water impact
/// at a jittered spot (two `Random.Range` draws, x then z). Returns each point's new
/// `wasSubmergedLastFrame`.
fn splashes(world: &mut World, inst: &Instance, infos: &[WaterInfo], was: &[bool]) -> Vec<bool> {
    let mut now = Vec::with_capacity(was.len());
    for (k, pt) in inst.def.points.iter().enumerate() {
        let p = inst.points[k];
        let under = infos[k].is_valid && p.y < infos[k].surface_level;
        if pt.splash && under != was[k] && inst.def.do_effects && point_speed(world, inst, pt.local) > 1.0 {
            let x = crate::rand::shared::isolated_range(world, "Buoyancy", "Buoyancy.BuoyancyFixedUpdateBatched", -0.25, 0.25);
            let z = crate::rand::shared::isolated_range(world, "Buoyancy", "Buoyancy.BuoyancyFixedUpdateBatched", -0.25, 0.25);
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
