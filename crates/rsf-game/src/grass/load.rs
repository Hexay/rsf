//! Loads the foliage set off the main thread: placements and materials (`data`), their LOD
//! meshes and textures, the terrain splats' biome colours (rock tint) and the map layers the
//! placement reads (`layers`); the main thread only moves the results into `Assets`.

use super::data::{self, MaterialDef, PlacementDef};
use super::layers::MapLayers;
use crate::assets::AssetDb;
use crate::terrain::WorldMap;
use crate::terrain::arrays::find_container_asset;
use crate::terrain::config::read_look;
use crate::{mesh, texture};
use bevy::image::Image;
use bevy::mesh::Mesh;
use crossbeam_channel::{Receiver, bounded};
use rsf_assets::typed::{self, Texture2D};
use rsf_assets::upload::{self, Role};
use rsf_assets::{Located, SectionId, behaviour};
use std::collections::HashMap;
use std::time::Instant;

const TERRAIN_CONFIG: &str = "assets/content/nature/terrain/config/terrain4.asset";

pub struct GrassLoad {
    pub placements: Vec<PlacementDef>,
    /// Per placement, indices into `meshes` for LOD 0..2.
    pub lods: Vec<[usize; 3]>,
    pub meshes: Vec<Mesh>,
    pub materials: Vec<(MaterialDef, [Option<Image>; 3])>,
    /// Linear `Splats[i]` colour per biome (Arid, Temperate, Tundra, Arctic, Jungle).
    pub splat_biomes: [[[f32; 3]; 5]; 8],
    pub layers: MapLayers,
    pub summary: String,
}

pub fn spawn_grass_loader(db: AssetDb, world: WorldMap) -> Receiver<Result<GrassLoad, String>> {
    let (tx, rx) = bounded(1);
    rayon::spawn(move || {
        _ = tx.send(load_grass(db, &world));
    });
    rx
}

/// Foliage meshes have one submesh (all 202 in client 26140533).
fn first_submesh(db: AssetDb, at: Located<'static>) -> Result<Mesh, String> {
    let m: typed::Mesh = db.res.typed(at).map_err(|e| e.to_string())?;
    let bytes = m
        .vertex_bytes(db.res.bundle(at.section))
        .map_err(|e| e.to_string())?;
    mesh::to_bevy(&m, &bytes)
        .map_err(|e| e.to_string())?
        .into_iter()
        .flatten()
        .next()
        .ok_or(format!("mesh {} has no triangles", m.name))
}

fn image(db: AssetDb, at: Located<'static>, role: Role) -> Option<Image> {
    let t: Texture2D = db.res.typed(at).ok()?;
    let gpu = upload::texture2d(&t, db.res.bundle(at.section), role).ok()?;
    Some(texture::to_image(gpu))
}

fn splat_biomes(db: AssetDb) -> [[[f32; 3]; 5]; 8] {
    let look = find_container_asset(db, TERRAIN_CONFIG)
        .and_then(|at| behaviour::fields(db.res, at).ok())
        .and_then(|cfg| read_look(&cfg, None));
    match look {
        Some(l) => std::array::from_fn(|s| std::array::from_fn(|b| l.splats[s].biomes[b].color)),
        None => [[[1.0; 3]; 5]; 8],
    }
}

fn load_grass(db: AssetDb, world: &WorldMap) -> Result<GrassLoad, String> {
    let t = Instant::now();
    let (placements, defs, warnings) = data::read_placements(db);
    if placements.is_empty() {
        return Err(format!("no foliage placements found ({})", warnings.join("; ")));
    }
    let mut mesh_index: HashMap<(SectionId, i64), usize> = HashMap::new();
    let mut meshes = Vec::new();
    let mut lods = Vec::with_capacity(placements.len());
    for p in &placements {
        let mut lod = [0usize; 3];
        for (slot, at) in lod.iter_mut().zip(p.meshes) {
            let key = (at.section, at.object.path_id);
            *slot = match mesh_index.get(&key) {
                Some(&i) => i,
                None => {
                    meshes.push(first_submesh(db, at).map_err(|e| format!("{}: {e}", p.name))?);
                    mesh_index.insert(key, meshes.len() - 1);
                    meshes.len() - 1
                }
            };
        }
        lods.push(lod);
    }
    let materials: Vec<_> = defs
        .into_iter()
        .map(|d| {
            let roles = [Role::Color, Role::Normal, Role::Color];
            let images = std::array::from_fn(|i| d.textures[i].and_then(|at| image(db, at, roles[i])));
            (d, images)
        })
        .collect();
    let verts: usize = meshes.iter().map(Mesh::count_vertices).sum();
    let summary = format!(
        "grass: {} placements, {} materials, {} LOD meshes ({verts} vertices) in {:.2}s{}",
        placements.len(),
        materials.len(),
        meshes.len(),
        t.elapsed().as_secs_f64(),
        if warnings.is_empty() {
            String::new()
        } else {
            format!("; {}", warnings.join("; "))
        }
    );
    Ok(GrassLoad {
        placements,
        lods,
        meshes,
        materials,
        splat_biomes: splat_biomes(db),
        layers: MapLayers::new(&world.map, world.heights.clone()),
        summary,
    })
}
