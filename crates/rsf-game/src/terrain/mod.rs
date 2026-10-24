//! Terrain from the `.map` (CLIENT.md step 7): the height layer decoded in Unity conventions
//! (`heights`), quadtree-LOD patches with skirts (`mesh`, `lod`), the splat/biome/alpha layers
//! as textures (`splat`), and a material blending the client's terrain texture arrays
//! (`material`, `config`, `arrays`; loaded off the main thread from the install).

pub mod arrays;
pub mod binding;
pub mod config;
pub mod heights;
pub mod lod;
pub mod material;
pub mod mesh;
pub mod splat;

use crate::assets::AssetDb;
use crate::material::gpu::RustMaterial;
use crate::perf::LoadGate;
use arrays::TerrainArrays;
use bevy::prelude::*;
use bevy::render::storage::ShaderBuffer;
use binding::{TerrainBinding, rebind_rust_materials};
use crossbeam_channel::Receiver;
use heights::Heights;
use lod::{TerrainPatches, update_terrain_patches};
use material::{
    TerrainMaterial, insert_layer_images, insert_terrain_shader, terrain_material, terrain_uniform,
};
use std::sync::Arc;

/// The loaded `.map` and its decoded rendered heights; the plugin's input.
#[derive(Resource, Clone)]
pub struct WorldMap {
    pub map: Arc<rustmap_format::Map>,
    pub heights: Arc<Heights>,
    /// The `.map` file, when it came from one.
    pub path: Option<String>,
}

pub struct TerrainPlugin;

/// The arrays' loader thread result, until it arrives.
#[derive(Resource)]
struct ArraysIncoming(Receiver<Result<TerrainArrays, String>>);

impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<TerrainMaterial>::default());
        insert_terrain_shader(&mut app.world_mut().resource_mut::<Assets<Shader>>());
        let db = *app.world().resource::<AssetDb>();
        let rx = arrays::spawn_array_loader(db);
        let mut gate = app.world_mut().resource_mut::<LoadGate>();
        gate.pending += 1;
        gate.other = true;
        app.insert_resource(ArraysIncoming(rx))
            .add_systems(Startup, setup_terrain)
            .add_systems(Update, (update_terrain_patches, receive_terrain_arrays));
    }
}

/// Fills the binding's map textures and flat-tint params, builds the material (placeholder
/// arrays until they load) and starts patches.
fn setup_terrain(
    mut commands: Commands,
    world: Res<WorldMap>,
    binding: Res<TerrainBinding>,
    mut images: ResMut<Assets<Image>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut materials: ResMut<Assets<TerrainMaterial>>,
    deferred: Option<Res<crate::rrp::TerrainInGBuffer>>,
) {
    let size = world.map.world.size as f32;
    let maps = insert_layer_images(&mut images, &binding, splat::layer_images(&world.map), size);
    let look = config::TerrainLook::default();
    binding.set_params(&mut buffers, terrain_uniform(&look, 0, size));
    let mut m = terrain_material(&maps, &binding);
    if deferred.is_some() {
        m.base.opaque_render_method = bevy::material::OpaqueRendererMethod::Deferred;
    }
    let material = materials.add(m);
    commands.insert_resource(maps);
    commands.insert_resource(TerrainPatches::new(world.heights.clone(), material));
}

/// Puts the loaded arrays and the install's splat looks into the binding and rebinds every
/// material that reads it.
#[allow(clippy::too_many_arguments)]
fn receive_terrain_arrays(
    mut commands: Commands,
    incoming: Option<Res<ArraysIncoming>>,
    patches: Option<Res<TerrainPatches>>,
    maps: Option<Res<material::TerrainImages>>,
    mut binding: ResMut<TerrainBinding>,
    mut gate: ResMut<LoadGate>,
    mut images: ResMut<Assets<Image>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut materials: ResMut<Assets<TerrainMaterial>>,
    mut surfaces: ResMut<Assets<RustMaterial>>,
) {
    let (Some(incoming), Some(patches), Some(maps)) = (incoming, patches, maps) else {
        return;
    };
    let Ok(result) = incoming.0.try_recv() else {
        return;
    };
    commands.remove_resource::<ArraysIncoming>();
    gate.pending -= 1;
    let a = match result {
        Ok(a) => a,
        Err(e) => {
            warn!("terrain arrays: {e}; flat splat colours instead");
            return;
        }
    };
    info!("{}", a.summary);
    let params = terrain_uniform(&a.look, a.slices, maps.size);
    binding.replace(&mut images, &mut buffers, (a.albedo, a.normal), params);
    if let Some(mut m) = materials.get_mut(&patches.material) {
        let method = m.base.opaque_render_method;
        *m = terrain_material(&maps, &binding);
        m.base.opaque_render_method = method;
    }
    rebind_rust_materials(&mut surfaces, &binding);
}
