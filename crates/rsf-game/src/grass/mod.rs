//! Vanilla's grass, flowers and splat rocks (`FoliagePlacement`s) on a `.map`: the client's
//! placement kernel ported to the CPU (`rules`, `layers`, `place`) over a camera-centred grid of
//! 16 m chunks (`stream`), drawn GPU-instanced with our own pipeline (`render`,
//! `assets/shaders/rust_grass.wesl`). Data and rules: `docs/client/GRASS.md`.

mod data;
pub mod export;
mod layers;
mod load;
mod place;
mod render;
mod rules;
mod stream;

use crate::assets::AssetDb;
use crate::perf::LoadGate;
use crate::terrain::WorldMap;
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::extract_resource::ExtractResource;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use crossbeam_channel::Receiver;
use data::Kind;
use load::GrassLoad;
use place::PlaceRule;
use std::sync::Arc;

pub use render::GrassRenderPlugin;

/// Instances keep full density to this distance and fade out by `GrassSettings::distance`.
pub const FULL_DENSITY: f32 = 30.0;

pub struct GrassPlugin {
    /// `_quality` of the kernel: where the fade reaches zero (metres).
    pub distance: f32,
}

#[derive(Resource, Clone, Copy)]
pub struct GrassSettings {
    pub distance: f32,
}

#[derive(Resource)]
struct GrassIncoming(Receiver<Result<GrassLoad, String>>);

/// The loaded set: placement rules, map layers and per-placement LOD meshes.
#[derive(Resource)]
pub struct GrassSet {
    pub rules: Arc<Vec<PlaceRule>>,
    pub layers: Arc<layers::MapLayers>,
    pub lods: Vec<[Handle<Mesh>; 3]>,
    pub material: Vec<u32>,
    pub keys: Vec<data::GrassKeys>,
}

/// Per material: x clip, y normal scale, z roughness/gloss, w specular/metallic; occlusion
/// strength, edge contrast, translucency, kind; wind; fade distance, full-density distance,
/// normal map present, two-sided. Mirrors `GrassParams` in the shader.
#[repr(C)]
#[derive(Clone, Copy, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub struct GrassParams {
    pub surface: [f32; 4],
    pub shading: [f32; 4],
    pub wind: [f32; 4],
    pub misc: [f32; 4],
}

#[derive(Clone)]
pub struct GrassMaterial {
    /// Albedo, normal (RG8), translucency or metallic/gloss.
    pub images: [Handle<Image>; 3],
    pub params: GrassParams,
}

#[derive(Resource, Clone, Default)]
pub struct GrassMaterials(pub Vec<GrassMaterial>);

impl ExtractResource<bevy::render::RenderApp> for GrassMaterials {
    type Source = Self;

    fn extract_resource(source: &Self) -> Self {
        source.clone()
    }
}

impl Plugin for GrassPlugin {
    fn build(&self, app: &mut App) {
        let db = *app.world().resource::<AssetDb>();
        let world = app.world().resource::<WorldMap>().clone();
        app.world_mut().resource_mut::<LoadGate>().pending += 1;
        app.insert_resource(GrassSettings {
            distance: self.distance,
        })
        .insert_resource(GrassIncoming(load::spawn_grass_loader(db, world)))
        .init_resource::<GrassMaterials>()
        .init_resource::<stream::GrassField>()
        .add_plugins(GrassRenderPlugin)
        .add_systems(
            Update,
            (receive_grass, stream::stream_grass_chunks, stream::update_grass_chunks).chain(),
        );
    }
}

fn fill(format: TextureFormat, px: &[u8]) -> Image {
    Image::new_fill(
        Extent3d::default(),
        TextureDimension::D2,
        px,
        format,
        RenderAssetUsages::RENDER_WORLD,
    )
}

fn receive_grass(
    mut commands: Commands,
    incoming: Option<Res<GrassIncoming>>,
    settings: Res<GrassSettings>,
    mut gate: ResMut<LoadGate>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<GrassMaterials>,
) {
    let Some(incoming) = incoming else { return };
    let Ok(result) = incoming.0.try_recv() else {
        return;
    };
    commands.remove_resource::<GrassIncoming>();
    gate.pending -= 1;
    let g = match result {
        Ok(g) => g,
        Err(e) => {
            warn!("grass: {e}");
            return;
        }
    };
    info!("{}", g.summary);
    let white = images.add(fill(TextureFormat::Rgba8UnormSrgb, &[255; 4]));
    let flat = images.add(fill(TextureFormat::Rg8Unorm, &[128, 128]));
    let mesh_handles: Vec<Handle<Mesh>> = g.meshes.into_iter().map(|m| meshes.add(m)).collect();
    let mut rules = Vec::with_capacity(g.placements.len());
    let mut material = Vec::with_capacity(g.placements.len());
    let mut keys = Vec::with_capacity(g.placements.len());
    for p in g.placements {
        rules.push(PlaceRule::new(p.rule, &g.materials[p.material].0, &g.splat_biomes));
        material.push(p.material as u32);
        keys.push(p.keys);
    }
    materials.0 = g
        .materials
        .into_iter()
        .map(|(d, imgs)| {
            let [a, n, x] = imgs;
            let has_normal = n.is_some() as u32 as f32;
            let kind = (d.kind == Kind::Standard) as u32 as f32;
            let mut shading = d.shading;
            let two_sided = shading[3];
            shading[3] = kind;
            debug!("grass material {} ({:?})", d.name, d.kind);
            GrassMaterial {
                images: [
                    a.map_or(white.clone(), |i| images.add(i)),
                    n.map_or(flat.clone(), |i| images.add(i)),
                    x.map_or(white.clone(), |i| images.add(i)),
                ],
                params: GrassParams {
                    surface: d.surface,
                    shading,
                    wind: d.wind,
                    misc: [settings.distance, FULL_DENSITY, has_normal, two_sided],
                },
            }
        })
        .collect();
    commands.insert_resource(GrassSet {
        lods: g
            .lods
            .iter()
            .map(|l| l.map(|i| mesh_handles[i].clone()))
            .collect(),
        material,
        keys,
        rules: Arc::new(rules),
        layers: Arc::new(g.layers),
    });
}
