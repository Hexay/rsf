//! Camera (fly controls, framed on the viewed prefab's bounds once it has loaded) and lighting.

use crate::load::receive::PrefabDefs;
use crate::sky;
use crate::spawn::SHADOW_ONLY_LAYER;
use bevy::camera::visibility::RenderLayers;
use bevy::camera_controller::free_camera::FreeCamera;
use bevy::light::{CascadeShadowConfigBuilder, GeneratedEnvironmentMapLight, GlobalAmbientLight};
use bevy::prelude::*;

/// cd/m²; with the 8000 lx sun this keeps shadowed sides readable.
const ENVIRONMENT_INTENSITY: f32 = 1500.0;
/// Sun shadows reach this far (Bevy's default 150 m is short for terrain).
const SHADOW_DISTANCE: f32 = 600.0;

/// Initial camera placement relative to the viewed prefab's bounds.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct View {
    /// Degrees around the prefab; 0 looks at its Unity +Z side (Bevy -Z).
    pub yaw: f32,
    /// Degrees above the horizon.
    pub pitch: f32,
    /// Distance multiplier; 1 frames the whole bounds.
    pub zoom: f32,
    /// Aim height as a fraction of the bounds, 0 bottom .. 1 top.
    pub aim: f32,
    /// Eye distance from the aim point in metres, overriding `zoom`.
    pub distance: Option<f32>,
    /// Vertical field of view in degrees; Rust's default `graphics.fov` is 75.
    pub fov: f32,
    /// The prefab to frame; None leaves the camera to its owner (replay).
    pub frame: Option<String>,
    pub framed: bool,
    /// Camera position and aim point in Unity world space (with a map); y NaN = on the ground.
    pub eye: Option<[f32; 3]>,
    pub look: Option<[f32; 3]>,
}

impl Default for View {
    fn default() -> Self {
        Self {
            yaw: 35.0,
            pitch: 25.0,
            zoom: 1.0,
            aim: 0.5,
            distance: None,
            fov: 75.0,
            frame: None,
            framed: false,
            eye: None,
            look: None,
        }
    }
}

/// Camera with the generated sky as its environment light, a sun (which also sees the
/// shadows-only layer), and a little ambient.
pub fn spawn_camera_and_lights(
    mut commands: Commands,
    view: Res<View>,
    mut images: ResMut<Assets<Image>>,
) {
    commands.spawn((
        Camera3d::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: view.fov.to_radians(),
            far: 8000.0,
            ..default()
        }),
        Transform::from_xyz(0.0, 2.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
        FreeCamera::default(),
        GeneratedEnvironmentMapLight {
            environment_map: images.add(sky::sky_cubemap()),
            intensity: ENVIRONMENT_INTENSITY,
            ..default()
        },
    ));
    commands.spawn((
        DirectionalLight {
            illuminance: 8_000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        RenderLayers::from_layers(&[0, SHADOW_ONLY_LAYER]),
        CascadeShadowConfigBuilder {
            num_cascades: 4,
            first_cascade_far_bound: 15.0,
            maximum_distance: SHADOW_DISTANCE,
            ..default()
        }
        .build(),
        Transform::from_xyz(-0.6, 1.0, -0.4).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.insert_resource(GlobalAmbientLight {
        brightness: 80.0,
        ..default()
    });
}

/// Places the camera on the viewed prefab once its definition (and so its bounds) is in.
pub fn frame_camera_on_prefab(
    mut view: ResMut<View>,
    defs: Res<PrefabDefs>,
    mut camera: Query<(&mut Transform, &mut FreeCamera), With<Camera3d>>,
) {
    if view.framed {
        return;
    }
    let Some(def) = view.frame.as_deref().and_then(|p| defs.get(p)) else {
        return;
    };
    let (min, max) = def.bounds.unwrap_or((Vec3::splat(-1.0), Vec3::splat(1.0)));
    let mut target = (min + max) * 0.5;
    target.y = min.y + (max.y - min.y) * view.aim;
    let radius = ((max - min).length() * 0.5).max(0.1);
    let dir = Quat::from_euler(
        EulerRot::YXZ,
        view.yaw.to_radians(),
        view.pitch.to_radians(),
        0.0,
    ) * Vec3::NEG_Z;
    let fit = radius / (view.fov.to_radians() * 0.5).tan();
    let eye = target + dir * view.distance.unwrap_or(fit * view.zoom);
    let Ok((mut t, mut cam)) = camera.single_mut() else {
        return;
    };
    *t = Transform::from_translation(eye).looking_at(target, Vec3::Y);
    cam.walk_speed = radius.clamp(2.0, 30.0);
    cam.run_speed = cam.walk_speed * 4.0;
    view.framed = true;
}
