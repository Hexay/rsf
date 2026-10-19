//! Stand-in meshes: capsules for players (skinned meshes are not drawn yet), cubes for entities
//! whose prefab doesn't resolve, and a ground plane when no map gives terrain.

use bevy::prelude::*;

/// Player capsule: `BasePlayer` radius-ish and 1.8 m tall, centred 0.9 m above the feet.
pub const CAPSULE_RADIUS: f32 = 0.35;
pub const CAPSULE_LENGTH: f32 = 1.1;
pub const CAPSULE_CENTRE: f32 = 0.9;

#[derive(Resource)]
pub struct Markers {
    pub cube: Handle<Mesh>,
    pub capsule: Handle<Mesh>,
    pub unknown: Handle<StandardMaterial>,
    pub player: Handle<StandardMaterial>,
}

/// A grey ground plane at sea level, when no map gives terrain.
pub fn spawn_ground_plane(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Mesh3d(meshes.add(Plane3d::default().mesh().size(4000.0, 4000.0))),
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::srgb(0.36, 0.38, 0.33),
            perceptual_roughness: 1.0,
            ..default()
        })),
    ));
}

pub fn spawn_markers(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(Markers {
        cube: meshes.add(Cuboid::new(0.5, 0.5, 0.5)),
        capsule: meshes.add(Capsule3d::new(CAPSULE_RADIUS, CAPSULE_LENGTH)),
        unknown: materials.add(Color::srgb(0.9, 0.2, 0.8)),
        player: materials.add(Color::srgb(0.2, 0.6, 1.0)),
    });
}
