//! Port of the Rust Render Pipeline's deferred path (default; `--lighting rrp`): opaque
//! RustSurface materials, grass and the terrain write Rust's G-buffer into bevy's deferred
//! prepass target (`assets/shaders/rrp_gbuffer.wesl`: vanilla's four targets bit-packed), then
//! one fullscreen pass of ours (`lighting`) lights it with RRP's indirect + directional maths
//! into the HDR target before bevy's forward opaque pass (sky dome, water and transparents stay
//! forward). `--lighting pbr` keeps the bevy_pbr forward path for A/B. docs/client/FIDELITY.md
//! § RRP deferred path.

mod cascades;
pub mod caster;
mod caster_cull;
pub mod gbuffer;
mod inputs;
mod lighting;
mod luts;
mod shaders;
mod shadow;

use bevy::camera::Camera3d;
use bevy::core_pipeline::prepass::DeferredPrepass;
use bevy::prelude::*;
use bevy::render::extract_component::{ExtractComponent, ExtractComponentPlugin};
use bevy::render::extract_resource::ExtractResourcePlugin;
use bevy::render::RenderApp;
use bevy::render::render_resource::TextureUsages;
use bevy::render::view::Msaa;

pub use caster_cull::{CascadeSpheres, CasterCounts, cull_casters};
pub use inputs::{RrpInputs, update_inputs};
pub use lighting::rrp_lighting;
pub use shaders::{CASTER as CASTER_SHADER, COPY as COPY_SHADER, insert_rrp_shaders};

/// Which lighting the opaque world gets.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RenderPath {
    /// Rust Render Pipeline port (G-buffer + our deferred lighting).
    #[default]
    Rrp,
    /// bevy_pbr forward shading (bring-up path, kept for A/B until parity).
    Pbr,
}

impl RenderPath {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "rrp" => Ok(Self::Rrp),
            "pbr" => Ok(Self::Pbr),
            _ => Err(format!("--lighting: want rrp or pbr, got {s}")),
        }
    }
}

/// Marks the camera lit by the RRP pass (extracted to the render world).
#[derive(Component, Clone, Copy, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct RrpCamera;

/// A reflection-probe face camera (`crate::probe`): lit by the RRP pass like `RrpCamera`, but
/// without sun shadows, grass, clouds or the pass dump.
#[derive(Component, Clone, Copy, ExtractComponent)]
#[extract_app(RenderApp)]
pub struct ProbeCamera;

/// Meshes visible only to probe faces this frame. Bevy's ViewVisibility is set by any view, so
/// consumers meaning "on screen or in the sun's cascades" (streaming, the dumps) skip these.
#[derive(Resource, Default)]
pub struct ProbeOnlyVisible(pub bevy::ecs::entity::EntityHashSet);

impl ProbeOnlyVisible {
    pub fn contains(set: Option<&Self>, e: Entity) -> bool {
        set.is_some_and(|s| s.0.contains(&e))
    }
}

/// Present when the terrain renders into the G-buffer (else forward bevy_pbr).
#[derive(Resource)]
pub struct TerrainInGBuffer;

pub struct RrpPlugin {
    /// `--no-sun-shadows`: lighting without RRP's shadow (for the shadowless reference).
    pub sun_shadows: bool,
    /// Off with `--terrain-forward`: the reference renderer has no terrain, and vanilla terrain
    /// writes the standard layout, so a G-buffer terrain over the ground prefabs just below it
    /// cannot be masked out of a comparison.
    pub terrain: bool,
}

impl Plugin for RrpPlugin {
    fn build(&self, app: &mut App) {
        if self.terrain {
            app.insert_resource(TerrainInGBuffer);
        }
        app.insert_resource(RenderPath::Rrp)
            .insert_resource(RrpInputs::new(self.sun_shadows))
            .add_plugins((
                ExtractComponentPlugin::<RrpCamera>::default(),
                ExtractComponentPlugin::<ProbeCamera>::default(),
                ExtractResourcePlugin::<RrpInputs>::default(),
            ))
            .add_systems(Startup, luts::load_luts)
            .add_systems(PostStartup, setup_rrp_camera)
            .add_systems(Update, inputs::update_inputs);
        if self.sun_shadows {
            caster::enable();
            shadow::add_shadow_systems(app);
        }
        lighting::add_render_systems(app);
    }
}

/// G-buffer prepass, no MSAA (the deferred path has none, as vanilla's), depth readable by the
/// lighting pass.
fn setup_rrp_camera(mut commands: Commands, mut cams: Query<(Entity, &mut Camera3d)>) {
    for (e, mut cam) in &mut cams {
        let usage: TextureUsages = cam.depth_texture_usages.into();
        cam.depth_texture_usages = (usage | TextureUsages::TEXTURE_BINDING).into();
        commands
            .entity(e)
            .insert((DeferredPrepass, Msaa::Off, RrpCamera));
    }
}
