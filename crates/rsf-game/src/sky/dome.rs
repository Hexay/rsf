//! The sky dome: an inside-out sphere around the camera drawn with `rust_sky.wesl`, its uniform
//! refreshed from the frame's SkyFrame.

use super::state::SkyFrame;
use crate::lighting::UNITY_TO_BEVY;
use bevy::asset::{Asset, Assets, Handle, uuid_handle};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::math::Vec4;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::reflect::TypePath;
use bevy::render::render_resource::{
    AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
};
use bevy::shader::{Shader, ShaderRef};

const SHADER: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7a51");
/// Dome radius as a fraction of the camera's far plane.
pub const DOME_FAR_FRACTION: f32 = 0.9;
/// TOD's sun quad spans 8 * tan(MeshSize / 2) on a unit dome; the Sun material's MeshScale 0.5
/// makes the solid disc half of the quad's half-extent.
const QUAD_SCALE: f32 = 8.0;
const DISC_SCALE: f32 = 0.5;

#[derive(Clone, Copy, Default, ShaderType, Debug)]
pub struct SkyUniform {
    pub beta_mie: Vec4,
    pub k_sun: Vec4,
    pub k_4pi: Vec4,
    pub sun_dir: Vec4,
    pub moon_dir: Vec4,
    pub sun_sky: Vec4,
    pub moon_sky: Vec4,
    pub moon_halo: Vec4,
    pub ground: Vec4,
    pub fog: Vec4,
    pub params: Vec4,
    pub night: Vec4,
    pub sun_mesh: Vec4,
    pub sun_size: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug, Default)]
pub struct SkyMaterial {
    #[uniform(0)]
    pub sky: SkyUniform,
    /// Volumetric clouds over the sky (`super::cloud_composite`); off while `clouds.misc.x` is 0.
    #[uniform(1)]
    pub clouds: super::cloud_composite::CloudCompositeUniform,
    #[texture(2)]
    #[sampler(3)]
    pub cloud_tex: Option<Handle<Image>>,
    #[texture(4)]
    pub far_field: Option<Handle<Image>>,
    #[storage(5, read_only)]
    pub cloud_ambient: Handle<bevy::render::storage::ShaderBuffer>,
}

impl Material for SkyMaterial {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn specialize(
        _: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

pub fn insert_sky_shader(shaders: &mut Assets<Shader>) {
    // Uuid handles never fail to insert.
    let _ = shaders.insert(
        &SHADER,
        Shader::from_wesl(
            include_str!("../../assets/shaders/rust_sky.wesl"),
            "embedded://rsf_game/rust_sky.wesl",
        ),
    );
}

#[derive(Component)]
pub struct SkyDome;

fn v4(v: [f32; 3], w: f32) -> Vec4 {
    Vec4::new(v[0], v[1], v[2], w)
}

/// The shader uniform for one sky evaluation.
pub fn uniform(f: &SkyFrame, sun_mesh_size_deg: f32) -> SkyUniform {
    let s = &f.scatter;
    let half_quad = 0.5 * QUAD_SCALE * (sun_mesh_size_deg.to_radians() * 0.5).tan();
    let disc = (half_quad * DISC_SCALE).atan();
    SkyUniform {
        beta_mie: v4(s.k.beta_mie, 0.0),
        k_sun: Vec4::from_array(s.k.k_sun),
        k_4pi: Vec4::from_array(s.k.k_4pi),
        sun_dir: v4(s.sun, 0.0),
        moon_dir: v4(s.moon, 0.0),
        sun_sky: v4(s.sun_sky, 0.0),
        moon_sky: v4(s.moon_sky, 0.0),
        moon_halo: v4(s.moon_halo, s.moon_halo_power),
        ground: v4(s.ground, 0.0),
        fog: v4(s.fog, s.fogginess),
        params: Vec4::new(s.brightness, s.contrast, UNITY_TO_BEVY, 0.0),
        night: Vec4::new(s.night_brightness, s.night_contrast, 0.0, 0.0),
        sun_mesh: v4(f.sun_mesh_color, f.sun_mesh_brightness),
        sun_size: Vec4::new(disc.cos(), half_quad.atan().cos(), 0.0, 0.0),
    }
}

pub fn spawn_dome(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<SkyMaterial>>,
    mut buffers: ResMut<Assets<bevy::render::storage::ShaderBuffer>>,
) {
    let material = SkyMaterial {
        cloud_ambient: buffers.add(super::cloud_composite::ambient_buffer()),
        ..default()
    };
    commands.spawn((
        SkyDome,
        Mesh3d(meshes.add(Sphere::new(1.0).mesh().uv(48, 24))),
        MeshMaterial3d(materials.add(material)),
        Transform::default(),
        NotShadowCaster,
        NotShadowReceiver,
    ));
}

type CameraView<'a> = (&'a GlobalTransform, &'a Projection);

/// Keeps the dome centred on the camera, just inside its far plane.
pub fn follow_camera(
    cams: Query<CameraView, (With<Camera3d>, Without<SkyDome>)>,
    mut domes: Query<&mut Transform, With<SkyDome>>,
) {
    let Some((cam, proj)) = cams.iter().next() else {
        return;
    };
    let far = match proj {
        Projection::Perspective(p) => p.far,
        _ => 1000.0,
    };
    for mut t in &mut domes {
        t.translation = cam.translation();
        t.scale = Vec3::splat(far * DOME_FAR_FRACTION);
    }
}

pub fn update_material(
    frame: Res<super::SkyNow>,
    domes: Query<&MeshMaterial3d<SkyMaterial>, With<SkyDome>>,
    mut materials: ResMut<Assets<SkyMaterial>>,
) {
    if !frame.is_changed() {
        return;
    }
    for h in &domes {
        if let Some(mut m) = materials.get_mut(&h.0) {
            m.sky = uniform(&frame.frame, frame.sun_mesh_size);
        }
    }
}
