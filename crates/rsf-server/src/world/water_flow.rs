//! `TerrainMeta.WaterFlowMap`: a byte angle per heightmap cell, from the shore vectors over Ocean | River | Lake.
//! Vanilla fills the whole map at load; here a cell is worked out when a point reads it.
//! TODO(exact): `WriteWaterFlowFromRivers` (a river path's tangents) overwrites the river cells.

use std::f32::consts::PI;

use bevy_ecs::prelude::*;
use rsf_ai::agent::rotation::{sleef_cosf, sleef_sinf};
use rsf_physics::Vec3;
use rsf_unity::{arr, cast, mathf};
use serde_json::json;

use super::terrain_meta_maps::{height_map, topology_map};
use super::terrain_meta_port::{TerrainMeta, one_over_size, position};
use crate::probe::{V, bits};
use crate::vector::answers::put_out;
use crate::vector::{FromValue, Json, Vector};
use crate::vehicle::shore_drift::ShoreMap;

/// Ocean | River | Lake.
const WATER_TOPOLOGY: i32 = 0x14080;

/// port: TerrainWaterFlowMapBurst.GetFlowDirections — at one point: x and z (None: no such map).
#[crate::probe::hit(vector = directions)]
pub fn direction(world: &World, p: Vec3) -> Option<[f32; 2]> {
    let meta = TerrainMeta::of(world)?;
    let res = height_map(world)?.res();
    let last = res as i32 - 1;
    let (o, s) = (position(&meta), one_over_size(&meta));
    let cell = |n: f32| cast::f32_i32(n * last as f32).clamp(0, last) as usize; // clamp-ok: a map has a cell, last >= 0
    let angle = byte_to_angle(flow_byte(world, res, cell((p.x - o.x) * s.x), cell((p.z - o.z) * s.z), s.x)?);
    Some([sleef_sinf(angle), sleef_cosf(angle)])
}

/// The recorded call: `direction` at each of `positions3D`, reported as `results`.
fn directions(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let points = v.args.get("positions3D").and_then(Json::as_array).ok_or("positions3D not recorded")?;
    let at = |p: &Json| {
        let p = Vec3::from_value(p).ok_or_else(|| format!("positions3D: can't decode {p}"))?;
        let [x, z] = direction(world, p).ok_or("no water flow map")?;
        Ok(json!({"x": bits(x), "y": bits(0.0), "z": bits(z)}))
    };
    let results = points.iter().map(at).collect::<Result<Vec<_>, String>>()?;
    put_out("results", V::Json(results.into()));
    Ok(None)
}

/// port: TerrainWaterFlowMap.WriteWaterFlowFromShoreVectors — cell (`x`, `z`); one off the water stays 0.
#[crate::probe::hit]
fn flow_byte(world: &World, res: usize, x: usize, z: usize, one_over_size: f32) -> Option<u8> {
    let (u, v) = (coordinate(x, res), coordinate(z, res));
    if topology_map(world)?.topology_radius(u, v, one_over_size, 16.0) & WATER_TOPOLOGY == 0 {
        return Some(0);
    }
    let [fx, fz, ..] = world.get_resource::<ShoreMap>()?.0.mainland.raw_vector(u, v);
    let n = arr::normalized([fx, 0.0, fz]);
    Some(angle_to_byte(mathf::atan2(n[0], n[2])))
}

fn coordinate(i: usize, res: usize) -> f32 {
    (i as f32 + 0.5) / res as f32
}

/// port: TerrainWaterFlowMap.ByteToAngle
#[crate::probe::hit]
pub fn byte_to_angle(b: u8) -> f32 {
    f32::from(b) / 255.0 * (PI * 2.0) - PI
}

/// port: TerrainWaterFlowMap.AngleToByte
#[crate::probe::hit]
pub fn angle_to_byte(a: f32) -> u8 {
    mathf::round_to_int((a.clamp(-PI, PI) + PI) / (PI * 2.0) * 255.0) as u8 // clamp-ok: consts, -PI < PI
}
