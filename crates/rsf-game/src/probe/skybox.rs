//! What the probe sees past its far clip: Unity's DrawSkybox with TOD's Skybox material, i.e. the
//! sky-only cube (`sky::envmap`), on a box of half-size `FAR` around the probe. The box is drawn
//! in the forward pass over the lit G-buffer, so it also hides geometry past 100 m per pixel,
//! as the far plane does in vanilla (the faces' planes are the box's sides).

use super::{FAR, LAYER, MainCamera};
use crate::lighting::{SkyReflection, UNITY_TO_BEVY};
use crate::sky::SkyNow;
use bevy::asset::{Asset, Handle, uuid_handle};
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey};
use bevy::prelude::*;
use bevy::reflect::TypePath;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::{Shader, ShaderRef};

const SHADER: Handle<Shader> = uuid_handle!("6f1f8f4e-3c55-4b8a-9c39-5b2b8f0f7ab0");

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct ProbeSkyMaterial {
    /// x: Unity -> Bevy radiance; yzw: TOD's GroundColor^Contrast (the sky below the horizon).
    #[uniform(0)]
    pub scale: Vec4,
    #[texture(1, dimension = "cube")]
    #[sampler(2)]
    pub sky: Handle<Image>,
}

impl Material for ProbeSkyMaterial {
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

pub fn insert_shader(shaders: &mut Assets<Shader>) {
    // Uuid handles never fail to insert.
    let _ = shaders.insert(
        &SHADER,
        Shader::from_wesl(
            include_str!("../../assets/shaders/rsf_probe_sky.wesl"),
            "embedded://rsf_game/rsf_probe_sky.wesl",
        ),
    );
}

#[derive(Component)]
pub struct ProbeSky;

pub fn spawn_skybox(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ProbeSkyMaterial>>,
) {
    commands.spawn((
        ProbeSky,
        Mesh3d(meshes.add(Cuboid::from_length(2.0 * FAR))),
        MeshMaterial3d(materials.add(ProbeSkyMaterial {
            scale: Vec4::new(UNITY_TO_BEVY, 0.0, 0.0, 0.0),
            sky: Handle::default(),
        })),
        Transform::default(),
        RenderLayers::layer(LAYER),
        NotShadowCaster,
        NotShadowReceiver,
        NoFrustumCulling,
    ));
}

/// Keeps the box on the camera and its inputs on the latest sky.
pub fn follow_sky(
    reflection: Option<Res<SkyReflection>>,
    now: Option<Res<SkyNow>>,
    main: Query<&Transform, (MainCamera, Without<ProbeSky>)>,
    mut sky: Query<(&mut Transform, &MeshMaterial3d<ProbeSkyMaterial>), With<ProbeSky>>,
    mut materials: ResMut<Assets<ProbeSkyMaterial>>,
) {
    let Ok((mut t, m)) = sky.single_mut() else {
        return;
    };
    if let Ok(cam) = main.single() {
        t.translation = cam.translation;
    }
    if let Some(r) = reflection.filter(|r| r.is_changed())
        && let Some(mut mat) = materials.get_mut(&m.0)
    {
        mat.sky = r.0.clone();
    }
    if let Some(n) = now.filter(|n| n.is_changed())
        && let Some(mut mat) = materials.get_mut(&m.0)
    {
        let s = &n.frame.scatter;
        let g = s.ground.map(|c| c.max(0.0).powf(s.contrast));
        mat.scale = Vec4::new(UNITY_TO_BEVY, g[0], g[1], g[2]);
    }
}
