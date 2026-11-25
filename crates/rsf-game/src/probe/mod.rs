//! TOD's "Primary Reflection Probe" rendered from the scene, as vanilla does
//! (docs/archive/il2cpp/reflection-probe.md): six 90° cameras at the main camera (`cameras`) light
//! terrain and world prefabs through the RRP pass, the sky-only cube fills everything past
//! 100 m (`skybox`), and `assemble` copies the faces into the cubemap the main camera's indirect
//! lighting samples and box-filters its mips. Feature `probe`; `RSF_SKY_PROBE=off` keeps the
//! sky-only cube (A/B).

mod assemble;
mod cameras;
mod dump;
mod skybox;

use crate::rrp::{RrpInputs, update_inputs};
use bevy::asset::RenderAssetUsages;
use bevy::camera::CameraUpdateSystems;
use bevy::camera::visibility::VisibilitySystems;
use bevy::light::SimulationLightSystems;
use bevy::prelude::*;
use bevy::render::extract_resource::{ExtractResource, ExtractResourcePlugin};
use bevy::render::RenderApp;
use bevy::render::render_resource::TextureUsages;
use bevy::transform::TransformSystems;

/// Face size: `TOD_Sky.ReflectionResolution` (64, the captured cube's size) = the sky cube's.
pub const FACE: u32 = crate::sky::envmap::FACE;
/// The probe prefab's far clip: nothing past it reaches the cube but the skybox.
pub const FAR: f32 = 100.0;
/// Render layer of what the probe sees (`cameras::CULLING_MASK`).
pub const LAYER: usize = 2;

/// The main camera (probe faces are Camera3d too, enabled from PostUpdate to extraction).
pub type MainCamera = (With<Camera3d>, Without<crate::rrp::ProbeCamera>);

/// The six face targets (wgpu cube face order) and the cubemap they are assembled into.
#[derive(Resource, Clone, ExtractResource)]
#[extract_app(RenderApp)]
pub struct ProbeTargets {
    pub faces: [Handle<Image>; 6],
    pub cube: Handle<Image>,
    /// A face renders this frame (the cube is re-assembled only then).
    pub rendering: bool,
}

pub struct ProbePlugin {
    /// All faces every frame (offline fidelity: deterministic, settled before a capture), else
    /// one face at a time, a cube per second (`cameras::FACE_INTERVAL`).
    pub every_frame: bool,
}

impl Plugin for ProbePlugin {
    fn build(&self, app: &mut App) {
        if std::env::var("RSF_SKY_PROBE").is_ok_and(|v| v == "off") {
            info!("probe: RSF_SKY_PROBE=off, sky-only reflection cube");
            return;
        }
        skybox::insert_shader(&mut app.world_mut().resource_mut::<Assets<Shader>>());
        assemble::insert_shader(&mut app.world_mut().resource_mut::<Assets<Shader>>());
        let targets = new_targets(&mut app.world_mut().resource_mut::<Assets<Image>>());
        app.insert_resource(targets)
            .init_resource::<crate::rrp::ProbeOnlyVisible>()
            .insert_resource(cameras::Slicing {
                every_frame: self.every_frame,
                next: 0,
                since: 0.0,
            })
            .add_plugins((
                MaterialPlugin::<skybox::ProbeSkyMaterial>::default(),
                ExtractResourcePlugin::<ProbeTargets>::default(),
            ))
            .add_systems(Startup, (cameras::spawn_cameras, skybox::spawn_skybox))
            .add_systems(First, cameras::hide_cameras)
            .add_systems(
                Update,
                (
                    cameras::tag_probe_visible,
                    bind_cube.after(update_inputs),
                    dump::dump_faces,
                ),
            )
            .add_systems(
                PostUpdate,
                (
                    cameras::show_cameras
                        .after(crate::sky::dome::follow_camera)
                        .before(TransformSystems::Propagate)
                        .before(CameraUpdateSystems),
                    skybox::follow_sky.before(TransformSystems::Propagate),
                    (cameras::collect_probe_only, cameras::drop_shadow_casters)
                        .chain()
                        .after(SimulationLightSystems::CheckLightVisibility)
                        .after(VisibilitySystems::CheckVisibility)
                        .before(crate::rrp::cull_casters),
                ),
            );
        assemble::add_render_systems(app);
    }
}

/// Black face targets and cube (the first frames' probe ambient is black; it converges as the
/// faces re-render through the previous cube).
fn new_targets(images: &mut Assets<Image>) -> ProbeTargets {
    let faces = std::array::from_fn(|_| {
        let mut img = Image::new_target_texture(
            FACE,
            FACE,
            bevy::render::render_resource::TextureFormat::Rgba16Float,
            None,
        );
        img.asset_usage = RenderAssetUsages::RENDER_WORLD;
        img.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        images.add(img)
    });
    let black = vec![0.0; (FACE * FACE * 4 * 6) as usize];
    let mut cube = crate::lighting::envlight::specular(&black);
    cube.texture_descriptor.usage |= TextureUsages::RENDER_ATTACHMENT;
    ProbeTargets {
        faces,
        cube: images.add(cube),
        rendering: false,
    }
}

/// The RRP lighting samples the rendered cube instead of the sky-only one.
fn bind_cube(targets: Res<ProbeTargets>, mut inputs: ResMut<RrpInputs>) {
    if inputs.sky_cube.as_ref() != Some(&targets.cube) {
        inputs.sky_cube = Some(targets.cube.clone());
    }
}
