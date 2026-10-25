//! The ocean material: our WESL (`assets/shaders/rust_ocean*.wesl`, modules `rsf_game::*`)
//! displaces the grid and shades it from the `Nature/Water/Ocean` material's values (shader
//! defaults where the material leaves one unset), the Beaufort-blended look and the wave, shore
//! and height textures. The uniform layout must match `rust_ocean_bindings.wesl`.

use super::data::OceanLook;
use bevy::asset::{Asset, Assets, Handle, uuid_handle};
use bevy::image::Image;
use bevy::math::Vec4;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::AlphaMode;
use bevy::reflect::TypePath;
use bevy::render::render_resource::{
    AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
};
use bevy::shader::{Shader, ShaderRef};
use rsf_assets::typed::Material as UnityMaterial;

const SHADER: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a31");
const BINDINGS: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a32");
const SHADE: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a33");

const SHADERS: [(Handle<Shader>, &str, &str); 3] = [
    (
        SHADER,
        "embedded://rsf_game/rust_ocean.wesl",
        include_str!("../../assets/shaders/rust_ocean.wesl"),
    ),
    (
        BINDINGS,
        "embedded://rsf_game/rust_ocean_bindings.wesl",
        include_str!("../../assets/shaders/rust_ocean_bindings.wesl"),
    ),
    (
        SHADE,
        "embedded://rsf_game/rust_ocean_shade.wesl",
        include_str!("../../assets/shaders/rust_ocean_shade.wesl"),
    ),
];

pub fn insert_ocean_shaders(shaders: &mut Assets<Shader>) {
    for (handle, path, source) in SHADERS {
        // Uuid handles never fail to insert.
        let _ = shaders.insert(&handle, Shader::from_wesl(source, path));
    }
}

/// Field comments name the material property (or source) of each lane.
#[derive(ShaderType, Clone, Debug, Default)]
pub struct OceanUniform {
    /// `_OceanOctaveScale` xyz, w wave time (s).
    pub octave: Vec4,
    /// `_LOD_scale` xyz, w terrain size (m).
    pub lod: Vec4,
    /// `_NearOctaveAmount0`, `_FarOctaveAmount0`, `_NearOctaveAmount1`, `_FarOctaveAmount1`.
    pub amounts: Vec4,
    /// OceanSettings distance / depth attenuation, `_MaxFoamDist`, `_FoamTexScale`.
    pub atten: Vec4,
    /// `_ShoreWaveLength`, `_ShoreWaveSteepness`, `_ShoreWaveAmpltude`, `_ShoreWaveSpeed`.
    pub shore0: Vec4,
    /// `_ShoreWaveDistanceAtten`, `_ShoreWaveDepthAtten`, `_ShoreWaveBreakerDepthAtten`,
    /// `_ShoreWaveNoiseAtten`.
    pub shore1: Vec4,
    /// `_ShoreWaveNoiseScale`, `_ShoreWaveShallowDepthAtten`, `_ShoreWaveFoamTrailAtten`,
    /// `_ShoreWaveFoamBreakerAtten`.
    pub shore2: Vec4,
    /// `_FallbackWorldUVScale`, `_FallbackNormalStrength1`, `_FallbackNormalStrength2`,
    /// `_ShoreFoamStrengh`.
    pub detail: Vec4,
    /// `_FallbackAnimVector1` xz, `_FallbackAnimVector2` xz.
    pub anim: Vec4,
    /// `_ShoreFadeFactor`, `_ShoreFadeFalloff`, `_ShoreFoamDepth`, ocean level.
    pub fade: Vec4,
    /// Look (linear): colour rgba, spec rgb + smoothness, foam amount/scale, foam colours.
    pub color: Vec4,
    pub spec: Vec4,
    pub foam: Vec4,
    pub foam_color: Vec4,
    pub base_foam_color: Vec4,
    /// Lighting (Unity units, `water::light`): towards the sun (Unity axes), sun radiance,
    /// flat ambient; x Unity -> Bevy scale, y probe mip offset.
    pub sun_dir: Vec4,
    pub sun: Vec4,
    pub ambient: Vec4,
    pub probe: Vec4,
}

fn v4(a: [f32; 4]) -> Vec4 {
    Vec4::from_array(a)
}

impl OceanUniform {
    /// Static lanes from the Unity material (`f`/`c` fall back to the shader's defaults).
    pub fn from_material(m: &UnityMaterial<'_>, octaves: [f32; 3], atten: [f32; 2], terrain_size: f32, level: f32) -> Self {
        let f = |k: &str, d: f32| m.float(k).unwrap_or(d);
        let c = |k: &str, d: [f32; 4]| m.color(k).unwrap_or(d);
        let (lod, a1, a2) = (
            c("_LOD_scale", [1.0; 4]),
            c("_FallbackAnimVector1", [0.5, 0.0, 0.5, 1.0]),
            c("_FallbackAnimVector2", [0.5, 0.0, -0.5, 1.0]),
        );
        Self {
            octave: Vec4::new(octaves[0], octaves[1], octaves[2], 0.0),
            lod: Vec4::new(lod[0], lod[1], lod[2], terrain_size),
            amounts: v4([
                f("_NearOctaveAmount0", 0.5),
                f("_FarOctaveAmount0", 0.5),
                f("_NearOctaveAmount1", 0.5),
                f("_FarOctaveAmount1", 0.5),
            ]),
            atten: v4([atten[0], atten[1], f("_MaxFoamDist", 350.0), f("_FoamTexScale", 0.5)]),
            shore0: v4([
                f("_ShoreWaveLength", 1.0),
                f("_ShoreWaveSteepness", 1.0),
                f("_ShoreWaveAmpltude", 1.0),
                f("_ShoreWaveSpeed", 1.0),
            ]),
            shore1: v4([
                f("_ShoreWaveDistanceAtten", 100.0),
                f("_ShoreWaveDepthAtten", 1.0),
                f("_ShoreWaveBreakerDepthAtten", 1.28),
                f("_ShoreWaveNoiseAtten", 1.0),
            ]),
            shore2: v4([
                f("_ShoreWaveNoiseScale", 1.0),
                f("_ShoreWaveShallowDepthAtten", 1.0),
                f("_ShoreWaveFoamTrailAtten", 1.0),
                f("_ShoreWaveFoamBreakerAtten", 1.0),
            ]),
            detail: v4([
                f("_FallbackWorldUVScale", 0.1),
                f("_FallbackNormalStrength1", 0.5),
                f("_FallbackNormalStrength2", 0.5),
                f("_ShoreFoamStrengh", 0.5),
            ]),
            anim: v4([a1[0], a1[2], a2[0], a2[2]]),
            fade: v4([
                f("_ShoreFadeFactor", 5.0),
                f("_ShoreFadeFalloff", 2.0),
                f("_ShoreFoamDepth", 1.0),
                level,
            ]),
            ..Default::default()
        }
    }

    pub fn set_look(&mut self, l: &OceanLook) {
        self.color = v4(l.color);
        self.spec = Vec4::new(l.spec[0], l.spec[1], l.spec[2], l.smoothness);
        self.foam = Vec4::new(l.foam_amount, l.foam_scale, 0.0, 0.0);
        self.foam_color = v4(l.foam_color);
        self.base_foam_color = v4(l.base_foam_color);
    }
}

#[derive(Asset, AsBindGroup, TypePath, Debug, Clone)]
pub struct OceanMaterial {
    #[uniform(0)]
    pub params: OceanUniform,
    #[texture(1, dimension = "2d_array")]
    #[sampler(2)]
    pub displacement: Handle<Image>,
    #[texture(3, dimension = "2d_array")]
    pub slopes: Handle<Image>,
    #[texture(4)]
    #[sampler(5)]
    pub shore: Handle<Image>,
    #[texture(6)]
    pub height: Handle<Image>,
    #[texture(7)]
    #[sampler(8)]
    pub normals1: Handle<Image>,
    #[texture(9)]
    pub normals2: Handle<Image>,
    #[texture(10)]
    pub foam: Handle<Image>,
    #[texture(11)]
    #[sampler(12)]
    pub ramp: Handle<Image>,
    #[texture(13, dimension = "cube")]
    #[sampler(14)]
    pub sky: Handle<Image>,
}

impl Material for OceanMaterial {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }

    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    /// Both faces, as vanilla's `Cull Off` (the underside is seen from below the surface).
    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}
