//! The deep sea's own terrain: `TerrainHeightMap.deepSeaHeights` (the sea floor, each island's and
//! floating city's baked heights blitted in after its ServerInit; truth deepseaheights.json), which
//! the nav tile builder samples inside `DeepSeaBounds`, and the manager's `InitShared` colliders
//! (four walls, the sea floor cube). docs/server/EVENTS.md § Deep sea.

use std::collections::HashMap;
use std::sync::Arc;

use base64::Engine;
use bevy_ecs::prelude::*;
use rsf_physics::library::{Part, PartShape, Trs};
use rsf_physics::math::{Quat, Vec3};
use rsf_physics::v3;

use crate::entity::invoke_handler::{InvokeAction, InvokeHandler, Key};

pub const APPLY: &str = "DeepSeaIsland.ApplyBakedDeepSeaVectors";
/// assets/bundled/prefabs/system/deep_sea_manager.prefab
const MANAGER_PREFAB: u32 = 3_677_290_196;
/// `DeepSeaManager.SeaFloorDepth`.
const SEA_FLOOR_DEPTH: f32 = -50.0;
const BOUNDS_MIN: [f32; 2] = rsf_nav::build::terrain::DEEP_SEA_MIN;
const BOUNDS_SIZE: f32 = rsf_nav::build::terrain::DEEP_SEA_SIZE;

/// A prefab's `BakedShoreVectors.ShoreVectorData` height part.
#[derive(Debug)]
pub struct Baked {
    world_size: f32,
    dimension: usize,
    info: (f32, f32),
    heights: Vec<i16>,
}

/// Per island / floating city prefab its baked heights (the cities bake none).
#[derive(Resource, Debug, Default)]
pub struct BakedHeights(HashMap<u32, Arc<Baked>>);

/// `deepSeaHeights`: `res`² shorts over `DeepSeaBounds` (the map heightmap's `res`).
#[derive(Resource, Debug, Clone)]
pub struct DeepSeaHeights {
    pub res: usize,
    pub data: Arc<Vec<i16>>,
}

/// truth deepseaheights.json as [`BakedHeights`] (missing: islands blit nothing).
pub fn load(world: &mut World, truth: &std::path::Path) {
    let json: serde_json::Value = std::fs::read_to_string(truth.join("deepseaheights.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let prefabs = world.resource::<crate::truth::Prefabs>();
    let mut out = HashMap::new();
    for (path, r) in json.get("prefabs").and_then(|p| p.as_object()).into_iter().flatten() {
        let (Some(id), Some(b)) = (prefabs.id_of(path), baked(r)) else { continue };
        out.insert(id, Arc::new(b));
    }
    world.insert_resource(BakedHeights(out));
}

fn baked(r: &serde_json::Value) -> Option<Baked> {
    // ApplyBakedDeepSeaVectors returns early without Distances and blits nothing without heights
    if !r.get("hasDistances").and_then(|v| v.as_bool()).unwrap_or(true) {
        return None;
    }
    let f = |v: &serde_json::Value| v.as_f64().map(|x| x as f32);
    let bytes = base64::engine::general_purpose::STANDARD.decode(r.get("heights")?.as_str()?).ok().filter(|b| !b.is_empty())?;
    let info = r.get("heightInfo")?.as_array()?;
    Some(Baked {
        world_size: f(r.get("worldSize")?)?,
        dimension: r.get("dimension")?.as_u64()? as usize,
        info: (f(info.first()?)?, f(info.get(1)?)?),
        heights: bytes.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c)).collect(),
    })
}

/// `BitUtility.Float2Short`.
fn float2short(f: f32) -> i16 {
    (f64::from(f) * 32766.0 + 0.5) as i32 as i16
}

/// `BitUtility.Short2Float`.
fn short2float(b: i16) -> f32 {
    (f64::from(b) * f64::from(3.051944e-5f32)) as f32
}

/// `TerrainMeta.NormalizeY` (Position.y −500, OneOverSize.y 1/1000).
fn normalize_y(y: f32) -> f32 {
    ((f64::from(y) + 500.0) * f64::from(1.0f32 / 1000.0)) as f32
}

/// The deep sea heightmap at `res`, created at the floor on first use.
fn heights(world: &mut World, res: usize) -> Mut<'_, DeepSeaHeights> {
    if world.get_resource::<DeepSeaHeights>().is_none_or(|h| h.res != res) {
        world.insert_resource(DeepSeaHeights { res, data: Arc::new(vec![floor(); res * res]) });
    }
    world.resource_mut::<DeepSeaHeights>()
}

fn floor() -> i16 {
    float2short(normalize_y(SEA_FLOOR_DEPTH))
}

#[crate::probe::hit]
/// port: TerrainHeightMap.ResetDeepSeaToFloor (`ClearDeepSeaTerrainData` at the close's end).
pub fn reset_to_floor(world: &mut World) {
    if let Some(mut h) = world.get_resource_mut::<DeepSeaHeights>() {
        let res = h.res;
        h.data = Arc::new(vec![floor(); res * res]);
    }
}

/// The nav builder's heightmap `res` (`TerrainMeta.HeightMap.res`); none without the builder.
fn map_res(world: &World) -> Option<usize> {
    world.get_resource::<crate::npc::navbuild::queue::TileBuilder>().map(|b| b.height_res())
}

/// A placed island's (`delay` 0) or floating city's (1) `Invoke(ApplyBakedDeepSeaVectors)`.
pub fn queue_apply(world: &mut World, e: Entity, delay: f32) {
    let Some(prefab) = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else { return };
    if !world.get_resource::<BakedHeights>().is_some_and(|b| b.0.contains_key(&prefab)) {
        return;
    }
    match world.get_resource_mut::<InvokeHandler>() {
        Some(mut h) => h.queue_add(InvokeAction { key: Key { sender: e, method: APPLY }, id: 0, initial: delay, repeat: -1.0, random: 0.0 }),
        None => apply(world, e),
    }
}

#[crate::probe::hit]
/// port: TerrainTexturing.ApplyBakedDeepSeaVectors — the prefab's heights blitted at the entity's
/// position and yaw, keeping the higher short per texel. Shore vectors: not ported.
pub fn apply(world: &mut World, e: Entity) {
    let Some(prefab) = world.get::<crate::entity::Networkable>(e).map(|n| n.prefab_id) else { return };
    let Some(b) = world.get_resource::<BakedHeights>().and_then(|h| h.0.get(&prefab).cloned()) else { return };
    let Some(res) = map_res(world) else { return };
    let Some(pos) = world.get::<crate::entity::Transform>(e).map(|t| t.position) else { return };
    let yaw = crate::math::unity::euler_angles(crate::entity::bounds::transform_rotation(world, e)).y;
    let mut h = heights(world, res);
    let data = Arc::make_mut(&mut h.data);
    blit(&b, res, pos.x, pos.z, yaw, |si, di| {
        let n = short2float(b.heights[si]);
        let v = float2short(normalize_y((f64::from(b.info.0) + f64::from(n) * f64::from(b.info.1)) as f32));
        if v > data[di] {
            data[di] = v;
        }
    });
}

#[crate::probe::hit]
/// port: TerrainTexturing.BlitBakedData — every destination texel of the rotated source square
/// (nearest source texel) as `(source index, destination index)`.
fn blit(b: &Baked, res: usize, x: f32, z: f32, yaw: f32, mut action: impl FnMut(usize, usize)) {
    let inv = f64::from(1.0f32 / BOUNDS_SIZE);
    let norm = |p: f32, min: f32| ((f64::from(p) - f64::from(min)) * inv) as f32;
    let (nx, nz) = (norm(x, BOUNDS_MIN[0]), norm(z, BOUNDS_MIN[1]));
    let (dim, dst) = (b.dimension, res as f32);
    let scale = (f64::from(b.world_size) / f64::from(dim as f32) / (f64::from(BOUNDS_SIZE) / f64::from(dst))) as f32;
    let (cx, cy) = ((f64::from(nx) * f64::from(dst)) as f32, (f64::from(nz) * f64::from(dst)) as f32);
    let half = dim as f32 * scale * 0.5;
    let f = (f64::from(yaw) * f64::from(std::f32::consts::PI / 180.0)) as f32;
    let (cos, sin) = (f64::from(f).cos() as f32, f64::from(f).sin() as f32);
    let (ac, as_) = (cos.abs(), sin.abs());
    let ex = (f64::from(ac) * f64::from(half) + f64::from(as_) * f64::from(half)) as f32;
    let ey = (f64::from(as_) * f64::from(half) + f64::from(ac) * f64::from(half)) as f32;
    let fl = |v: f64| (v as f32).floor() as i32;
    let ce = |v: f64| (v as f32).ceil() as i32;
    let (left, right) = (fl(f64::from(cx) - f64::from(ex)), ce(f64::from(cx) + f64::from(ex)));
    let (top, bottom) = (fl(f64::from(cy) - f64::from(ey)), ce(f64::from(cy) + f64::from(ey)));
    let n = res as i32;
    if right < 0 || left >= n || bottom < 0 || top >= n {
        return;
    }
    let c = |v: i32| v.clamp(0, n - 1);
    let pivot = f64::from(dim as f32 * 0.5);
    for zz in c(top)..=c(bottom) {
        for i in c(left)..=c(right) {
            let a = ((f64::from(i as f32) + 0.5) - f64::from(cx)) as f32;
            let bz = ((f64::from(zz as f32) + 0.5) - f64::from(cy)) as f32;
            let sx = ((f64::from(cos) * f64::from(a) - f64::from(sin) * f64::from(bz)) / f64::from(scale)) as f32;
            let sz = ((f64::from(sin) * f64::from(a) + f64::from(cos) * f64::from(bz)) / f64::from(scale)) as f32;
            let (u, v) = ((pivot + f64::from(sx)) as i32, (pivot + f64::from(sz)) as i32);
            if (0..dim as i32).contains(&u) && (0..dim as i32).contains(&v) {
                action(v as usize * dim + u as usize, zz as usize * res + i as usize);
            }
        }
    }
}

/// The deep sea heightmap for a build at `res`, the floor until an island blits into it.
pub fn layer_at(world: &mut World, res: usize) -> Arc<Vec<i16>> {
    heights(world, res).data.clone()
}

/// The colliders `prefab`'s InitShared adds beyond its prefab's ([`manager_parts`] for the deep
/// sea manager).
/// Gotcha: by prefab id, not `Prefabs`, which a save load runs without.
pub fn runtime_parts(prefab: u32) -> Vec<Part> {
    if prefab == MANAGER_PREFAB { manager_parts() } else { Vec::new() }
}

#[crate::probe::hit]
/// port: DeepSeaManager.InitShared's `CreateColliders` / `CreateSeaFloor` — under a "Colliders"
/// child at identity: four 1 m walls on `DeepSeaBounds`' sides (layer 0) and the floor cube (a
/// unit box scaled to the bounds' xz at `SeaFloorDepth`, layer 16).
fn manager_parts() -> Vec<Part> {
    let id = Trs { position: Vec3::ZERO, rotation: Quat::IDENTITY, scale: Vec3::ONE };
    let (s, h) = (BOUNDS_SIZE, BOUNDS_SIZE / 2.0);
    let wall = |center: Vec3, size: Vec3| Part { layer: 0, exclude_layers: 0, chain: vec![id, id], shape: PartShape::Box { center, size } };
    let floor = Trs { position: v3(0.0, SEA_FLOOR_DEPTH, 0.0), rotation: Quat::IDENTITY, scale: v3(s, 1.0, s) };
    vec![
        wall(v3(-h, 0.0, 0.0), v3(1.0, s, s)),
        wall(v3(h, 0.0, 0.0), v3(1.0, s, s)),
        wall(v3(0.0, 0.0, -h), v3(s, s, 1.0)),
        wall(v3(0.0, 0.0, h), v3(s, s, 1.0)),
        Part { layer: 16, exclude_layers: 0, chain: vec![id, floor], shape: PartShape::Box { center: Vec3::ZERO, size: Vec3::ONE } },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blit_centres_the_source_on_the_entity() {
        let b = Baked { world_size: 512.0, dimension: 64, info: (0.0, 1.0), heights: vec![0; 64 * 64] };
        let mut hits = Vec::new();
        blit(&b, 1025, -5900.0, 0.0, 0.0, |si, di| hits.push((si, di)));
        assert!(hits.len() > 64 * 64 && hits.iter().all(|&(s, d)| s < 64 * 64 && d < 1025 * 1025));
        assert_eq!(hits.iter().find(|h| h.1 == 512 * 1025 + 512).map(|h| h.0), Some(32 * 64 + 32));
        assert_eq!(floor(), float2short(0.45));
    }
}
