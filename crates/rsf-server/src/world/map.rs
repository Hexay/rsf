//! Loading a `.map` with `rsf-map` into a [`WorldInfo`].

use std::path::Path;

use rsf_proto::generated::protobuf::{PathData, PrefabData, VectorData};
use rsf_map::Vec3 as MapVec3;

use super::checksum::world_checksum;
use super::{HeightMap, WorldInfo};
use crate::Error;

/// Reads `path`; the seed comes from its vanilla file name (`proceduralmap.<size>.<seed>.<save
/// protocol>.map`) or, failing that, from `seed`. A file name that disagrees with the map's own
/// size, or with an explicit `seed`, is an error: `Approved` must describe this exact map.
pub fn load(path: &Path, seed: Option<u32>) -> Result<WorldInfo, Error> {
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let named = path
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(size_and_seed_from_name);
    let seed = match (named, seed) {
        (Some((_, a)), Some(b)) if a != b => {
            return Err(
                format!("{}: file name seed {a} != server.seed {b}", path.display()).into(),
            );
        }
        (Some((_, s)), _) | (None, Some(s)) => s,
        (None, None) => {
            return Err(format!(
                "{}: no seed in the file name; pass +server.seed",
                path.display()
            )
            .into());
        }
    };
    let world = from_bytes(&bytes, seed)?;
    if let Some((size, _)) = named
        && size != world.size
    {
        return Err(format!(
            "{}: file name size {size} != map size {}",
            path.display(),
            world.size
        )
        .into());
    }
    Ok(world)
}

/// port: WorldSerialization.ReadWorldData
#[crate::probe::hit]
pub fn from_bytes(bytes: &[u8], seed: u32) -> Result<WorldInfo, Error> {
    let map = rsf_map::parse(bytes).map_err(|e| format!("bad .map: {e:?}"))?;
    let size = map.world.size;
    let height = map
        .layer("height")
        .and_then(|b| HeightMap::from_layer(size, b))
        .ok_or("map has no square height layer")?;
    let prefabs: Vec<PrefabData> = map
        .world
        .prefabs
        .iter()
        .map(|p| PrefabData {
            category: Some(p.category.clone()),
            id: p.id,
            position: vector(p.position),
            rotation: vector(p.rotation),
            scale: vector(p.scale),
        })
        .collect();
    let paths = map.world.paths.iter().map(path_data).collect();
    Ok(WorldInfo {
        size,
        seed,
        checksum: world_checksum(&prefabs),
        prefabs,
        paths,
        height,
        valid_bounds: None,
    })
}

/// `proceduralmap.<size>.<seed>.<protocol>.map` (World.MapFileName); anything else is `None`.
pub fn size_and_seed_from_name(name: &str) -> Option<(u32, u32)> {
    let mut parts = name.strip_suffix(".map")?.split('.');
    parts.next()?;
    let size = parts.next()?.parse().ok()?;
    let seed = parts.next()?.parse().ok()?;
    Some((size, seed))
}

fn vector(v: MapVec3) -> VectorData {
    VectorData {
        x: v.x,
        y: v.y,
        z: v.z,
    }
}

fn path_data(p: &rsf_map::Path) -> PathData {
    PathData {
        name: Some(p.name.clone()),
        spline: p.spline,
        start: p.start,
        end: p.end,
        width: p.width,
        inner_padding: p.inner_padding,
        outer_padding: p.outer_padding,
        inner_fade: p.inner_fade,
        outer_fade: p.outer_fade,
        random_scale: p.random_scale,
        mesh_offset: p.mesh_offset,
        terrain_offset: p.terrain_offset,
        splat: p.splat,
        topology: p.topology,
        nodes: p.nodes.iter().copied().map(vector).collect(),
        hierarchy: p.hierarchy,
    }
}
