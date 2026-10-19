//! The ocean, driven by the install's water data (`data`): a camera-centred grid reaching the
//! horizon (`grid`) displaced by vanilla's baked wave frames (`sim`, `field`) and shore waves
//! along the shore vector map (`shore`), shaded by our WESL port of `Nature/Water/Ocean`
//! (`material`). Needs a `.map` (the world plugin adds it). If the install's water data can't be
//! read, the old flat plane stands in.

pub mod data;
mod field;
mod grid;
mod images;
mod material;
pub mod shore;
pub mod sim;

use crate::assets::AssetDb;
use crate::perf::LoadGate;
use crate::terrain::WorldMap;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::ecs::system::SystemParam;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use crossbeam_channel::{Receiver, bounded};
use data::{OceanAssets, OceanLook};
use field::WaveLayers;
use material::{OceanMaterial, OceanUniform, insert_ocean_shaders};
use sim::OceanSim;

pub const OCEAN_LEVEL: f32 = 0.0;
/// `OceanScale` of the Clear weather preset (what the fidelity scenes pin).
const CLEAR_BEAUFORT: f32 = 1.0;

pub struct WaterPlugin;

#[derive(Resource)]
struct Incoming(Receiver<Result<OceanAssets, String>>);

#[derive(Component)]
struct OceanSurface;

#[derive(Resource)]
struct Ocean {
    material: Handle<OceanMaterial>,
    displacement: Handle<Image>,
    slopes: Handle<Image>,
    sim: Option<OceanSim>,
    layers: WaveLayers,
    octaves: [f32; 2],
    beaufort: f32,
}

impl Plugin for WaterPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(MaterialPlugin::<OceanMaterial>::default());
        insert_ocean_shaders(&mut app.world_mut().resource_mut::<Assets<Shader>>());
        let db = *app.world().resource::<AssetDb>();
        let (tx, rx) = bounded(1);
        rayon::spawn(move || {
            _ = tx.send(data::load_ocean(db));
        });
        let mut gate = app.world_mut().resource_mut::<LoadGate>();
        gate.pending += 1;
        gate.other = true;
        app.insert_resource(Incoming(rx))
            .add_systems(Update, (receive_ocean, (follow_camera, animate_waves)).chain());
    }
}

/// The look between the two Beaufort steps around `beaufort`.
fn blended_look(spectra: &[(f32, OceanLook)], beaufort: f32) -> OceanLook {
    let b: Vec<f32> = spectra.iter().map(|s| s.0).collect();
    let (i, j, t) = sim::pick(&b, beaufort);
    match (spectra.get(i), spectra.get(j)) {
        (Some(a), Some(c)) => a.1.lerp(&c.1, t),
        _ => OceanLook::default(),
    }
}

#[derive(SystemParam)]
struct OceanAssetStores<'w> {
    images: ResMut<'w, Assets<Image>>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<OceanMaterial>>,
    fallback: ResMut<'w, Assets<StandardMaterial>>,
}

fn receive_ocean(
    mut commands: Commands,
    incoming: Option<Res<Incoming>>,
    world: Option<Res<WorldMap>>,
    mut gate: ResMut<LoadGate>,
    stores: OceanAssetStores,
) {
    let OceanAssetStores {
        images: mut assets,
        mut meshes,
        mut materials,
        mut fallback,
    } = stores;
    let (Some(incoming), Some(world)) = (incoming, world) else {
        return;
    };
    let Ok(result) = incoming.0.try_recv() else {
        return;
    };
    commands.remove_resource::<Incoming>();
    gate.pending -= 1;
    let a = match result {
        Ok(a) => a,
        Err(e) => {
            warn!("ocean: {e}; flat placeholder plane instead");
            crate::world::water::spawn_placeholder_ocean(&mut commands, &mut meshes, &mut fallback, world.heights.size);
            return;
        }
    };
    info!("{}", a.summary);
    let shore = shore::ShoreMap::build(&world.heights, OCEAN_LEVEL);
    let s = &a.settings;
    let mut params = OceanUniform::from_material(
        &a.material,
        s.octave_scales,
        [s.distance_atten, s.depth_atten],
        world.heights.size,
        OCEAN_LEVEL,
    );
    params.set_look(&blended_look(&s.spectra, CLEAR_BEAUFORT));
    let mut add = |img: Option<Image>, stand_in: [u8; 4]| assets.add(img.unwrap_or_else(|| images::solid(stand_in)));
    let (normals1, normals2) = (add(a.images.normals1, [128, 128, 0, 255]), add(a.images.normals2, [128, 128, 0, 255]));
    let (foam, ramp) = (add(a.images.foam, [0; 4]), add(a.images.ramp, [255; 4]));
    let (displacement, slopes) = (assets.add(images::wave_array()), assets.add(images::wave_array()));
    let material = materials.add(OceanMaterial {
        params,
        displacement: displacement.clone(),
        slopes: slopes.clone(),
        shore: assets.add(images::shore_image(&shore)),
        height: assets.add(images::height_image(&world.heights)),
        normals1,
        normals2,
        foam,
        ramp,
    });
    commands.spawn((
        Name::new("ocean"),
        OceanSurface,
        Mesh3d(meshes.add(grid::ocean_mesh(&grid::OCEAN_GRID))),
        MeshMaterial3d(material.clone()),
        Transform::from_xyz(0.0, OCEAN_LEVEL, 0.0),
        NoFrustumCulling,
        NotShadowCaster,
        NotShadowReceiver,
    ));
    commands.insert_resource(Ocean {
        material,
        displacement,
        slopes,
        sim: a.sim,
        layers: WaveLayers::default(),
        octaves: [s.octave_scales[0], s.octave_scales[1]],
        beaufort: CLEAR_BEAUFORT,
    });
}

/// Keeps the grid centred under the camera, snapped to its centre spacing.
fn follow_camera(
    camera: Query<&GlobalTransform, With<Camera3d>>,
    mut ocean: Query<&mut Transform, With<OceanSurface>>,
) {
    let (Ok(cam), Ok(mut t)) = (camera.single(), ocean.single_mut()) else {
        return;
    };
    let step = grid::OCEAN_GRID.spacing;
    let p = cam.translation();
    t.translation = Vec3::new((p.x / step).round() * step, OCEAN_LEVEL, (p.z / step).round() * step);
}

/// Writes this frame's wave layers and wave time.
fn animate_waves(
    time: Res<Time>,
    ocean: Option<ResMut<Ocean>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<OceanMaterial>>,
) {
    let Some(mut ocean) = ocean else {
        return;
    };
    let t = time.elapsed_secs_wrapped();
    let ocean = &mut *ocean;
    if let Some(sim) = &ocean.sim {
        ocean.layers.update(sim, t, ocean.beaufort, ocean.octaves);
        for (h, bytes) in [(&ocean.displacement, &ocean.layers.displacement), (&ocean.slopes, &ocean.layers.slopes)] {
            if let Some(mut img) = images.get_mut(h) {
                img.data = Some(bytes.clone());
            }
        }
    }
    if let Some(mut m) = materials.get_mut(&ocean.material) {
        m.params.octave.w = t;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_blend_between_beaufort_steps() {
        let look = |c: f32| OceanLook {
            color: [c; 4],
            ..Default::default()
        };
        let spectra = [(0.0, look(0.0)), (5.0, look(1.0)), (10.0, look(3.0))];
        assert!((blended_look(&spectra, 1.0).color[0] - 0.2).abs() < 1e-6);
        assert!((blended_look(&spectra, 7.5).color[0] - 2.0).abs() < 1e-6);
    }
}
