//! The client's terrain texture arrays and look, read from the install on a rayon thread. The
//! TerrainConfig asset is found by its container path; its `AlbedoArrays`/`NormalArrays` list
//! one array per quality (0 = full size; the client picks by the texture mip limit).

use super::config::{TerrainLook, read_look};
use crate::assets::AssetDb;
use crate::texture;
use bevy::asset::RenderAssetUsages;
use bevy::image::Image;
use bevy::render::render_resource::{
    Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension,
};
use crossbeam_channel::{Receiver, bounded};
use rsf_assets::object::Value;
use rsf_assets::serialized::CLASS_ASSETBUNDLE;
use rsf_assets::typed::{Material, Texture2DArray};
use rsf_assets::{Located, SectionId, assetbundle, behaviour, upload};
use std::time::Instant;

/// Temperate maps' config; `-hapis` and `-tropical` are the other two.
const CONFIG_PATH: &str = "assets/content/nature/terrain/config/terrain4.asset";
/// Array quality: 0 = 2048 px slices.
const QUALITY: usize = 0;

pub struct TerrainArrays {
    pub albedo: Image,
    pub normal: Image,
    pub slices: u32,
    pub look: TerrainLook,
    pub summary: String,
}

/// A 1x1, one-slice grey array: binds until the real arrays arrive.
pub fn placeholder_array() -> Image {
    let mut image = Image::new_fill(
        Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[128, 128, 128, 255],
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..Default::default()
    });
    image
}

pub fn spawn_array_loader(db: AssetDb) -> Receiver<Result<TerrainArrays, String>> {
    let (tx, rx) = bounded(1);
    rayon::spawn(move || {
        _ = tx.send(load_terrain_arrays(db));
    });
    rx
}

/// The object a bundle's AssetBundle container lists under `path`.
pub(crate) fn find_container_asset(db: AssetDb, path: &str) -> Option<Located<'static>> {
    let res = db.res;
    let ids: Vec<SectionId> = res.ids().collect();
    ids.into_iter().find_map(|id| {
        let s = res.section(id).ok()?;
        let path_id =
            s.sf.objects
                .iter()
                .filter(|o| o.class_id == CLASS_ASSETBUNDLE)
                .filter_map(|o| assetbundle::read(&s.data, o).ok())
                .flatten()
                .find(|e| e.path == path)?
                .path_id;
        let object = res.object(id, path_id).ok()??;
        Some(Located {
            section: id,
            object,
        })
    })
}

fn load_array(db: AssetDb, from: SectionId, list: &Value<'_>) -> Result<Image, String> {
    let r = list
        .as_array()
        .and_then(|a| a.get(QUALITY))
        .and_then(Value::as_asset_ref)
        .ok_or("array reference missing")?;
    let at = db
        .res
        .resolve(from, r)
        .map_err(|e| e.to_string())?
        .ok_or("array unresolved")?;
    let a: Texture2DArray = db.res.typed(at).map_err(|e| e.to_string())?;
    let gpu = upload::texture2d_array(&a, db.res.bundle(at.section)).map_err(|e| e.to_string())?;
    Ok(texture::to_image(gpu))
}

fn load_terrain_arrays(db: AssetDb) -> Result<TerrainArrays, String> {
    let t = Instant::now();
    let at = find_container_asset(db, CONFIG_PATH).ok_or(format!("no {CONFIG_PATH}"))?;
    let cfg = behaviour::fields(db.res, at).map_err(|e| e.to_string())?;
    let material = cfg
        .get("Material")
        .and_then(Value::as_asset_ref)
        .and_then(|r| db.res.resolve(at.section, r).ok().flatten())
        .and_then(|m| db.res.typed::<Material>(m).ok());
    let look = read_look(&cfg, material.as_ref()).ok_or("TerrainConfig Splats unreadable")?;
    let field = |name: &str| cfg.get(name).ok_or(format!("TerrainConfig has no {name}"));
    let albedo = load_array(db, at.section, field("AlbedoArrays")?)?;
    let normal = load_array(db, at.section, field("NormalArrays")?)?;
    let size = albedo.texture_descriptor.size;
    Ok(TerrainArrays {
        summary: format!(
            "terrain arrays {}x{}x{} ({} mips) and look from {CONFIG_PATH} (material {}) in {:.2}s",
            size.width,
            size.height,
            size.depth_or_array_layers,
            albedo.texture_descriptor.mip_level_count,
            material
                .as_ref()
                .map_or("missing".into(), |m| m.name.to_string()),
            t.elapsed().as_secs_f64()
        ),
        slices: size.depth_or_array_layers,
        albedo,
        normal,
        look,
    })
}
