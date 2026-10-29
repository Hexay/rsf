//! The six face cameras. They carry `Disabled` from `First` until `PostUpdate`, so the Update
//! systems' single-camera queries never see them; `show_cameras` re-enables them at the main
//! camera before transform propagation, visibility and extraction.

use super::{FAR, LAYER, MainCamera, ProbeTargets};
use crate::rrp::{ProbeCamera, ProbeOnlyVisible};
use crate::spawn::{DrawOrigin, UnityLayer};
use crate::terrain::material::TerrainMaterial;
use bevy::camera::visibility::{CascadesVisibleEntities, RenderLayers, VisibleEntities};
use std::any::TypeId;
use bevy::camera::{Hdr, ImageRenderTarget, RenderTarget};
use bevy::core_pipeline::prepass::DeferredPrepass;
use bevy::ecs::entity_disabling::Disabled;
use bevy::prelude::*;
use bevy::render::render_resource::TextureUsages;
use bevy::render::view::{DebandDither, Msaa, Tonemapping};

/// TOD_Sky.Reflection.CullingMask in the map scene: World, Construction, Terrain, Tree.
const CULLING_MASK: u32 = 1_084_293_120;

#[derive(Component)]
pub struct ProbeFace(pub usize);

/// Live: one face per this many seconds, a whole cube per `TOD_Sky.ReflectionUpdateInterval` (1 s).
const FACE_INTERVAL: f32 = 1.0 / 6.0;

#[derive(Resource)]
pub struct Slicing {
    pub every_frame: bool,
    /// The face rendered next when slicing.
    pub next: usize,
    /// Seconds since the last sliced face.
    pub since: f32,
}

/// Forward and up of cube face `f` (wgpu order) in Bevy axes. The camera image is the face
/// mirrored in x (cube faces are left-handed); `assemble` flips it back.
fn face_basis(f: usize) -> (Vec3, Vec3) {
    match f {
        0 => (Vec3::X, Vec3::Y),
        1 => (Vec3::NEG_X, Vec3::Y),
        2 => (Vec3::Y, Vec3::NEG_Z),
        3 => (Vec3::NEG_Y, Vec3::Z),
        4 => (Vec3::Z, Vec3::Y),
        _ => (Vec3::NEG_Z, Vec3::Y),
    }
}

pub fn spawn_cameras(mut commands: Commands, targets: Res<ProbeTargets>) {
    for (f, face) in targets.faces.iter().enumerate() {
        commands.spawn((
            ProbeCamera,
            ProbeFace(f),
            Disabled,
            Camera3d {
                depth_texture_usages: (TextureUsages::RENDER_ATTACHMENT
                    | TextureUsages::TEXTURE_BINDING)
                    .into(),
                ..default()
            },
            Camera {
                // Before the main camera (order 0), which assembles the faces.
                order: f as isize - 16,
                clear_color: ClearColorConfig::Custom(Color::BLACK),
                ..default()
            },
            RenderTarget::Image(ImageRenderTarget {
                handle: face.clone(),
                scale_factor: 1.0,
            }),
            Projection::Perspective(PerspectiveProjection {
                fov: std::f32::consts::FRAC_PI_2,
                aspect_ratio: 1.0,
                near: 0.1,
                // Culling only: the skybox at FAR hides the rest; this reaches the face corners.
                far: FAR * 3f32.sqrt(),
                ..default()
            }),
            (Hdr, Tonemapping::None, DebandDither::Disabled, Msaa::Off, DeferredPrepass),
            RenderLayers::layer(LAYER),
            Transform::default(),
        ));
    }
}

pub fn hide_cameras(mut commands: Commands, cams: Query<Entity, With<ProbeCamera>>) {
    for e in &cams {
        commands.entity(e).insert(Disabled);
    }
}

type HiddenFace<'a> = (
    Entity,
    &'a ProbeFace,
    &'a mut Transform,
    &'a mut Camera,
    &'a mut Projection,
);

/// Places the faces at the main camera (TOD's probe sits at the dome = the camera) and picks
/// this frame's active ones.
pub fn show_cameras(
    mut commands: Commands,
    time: Res<Time<Real>>,
    mut slicing: ResMut<Slicing>,
    mut targets: ResMut<ProbeTargets>,
    main: Query<&Transform, MainCamera>,
    mut cams: Query<HiddenFace, (With<ProbeCamera>, With<Disabled>)>,
) {
    let Ok(eye) = main.single().map(|t| t.translation) else {
        return;
    };
    slicing.since += time.delta_secs();
    let due = slicing.since >= FACE_INTERVAL;
    if due {
        slicing.since = 0.0;
    }
    let next = slicing.next;
    for (e, face, mut t, mut cam, mut proj) in &mut cams {
        let (fwd, up) = face_basis(face.0);
        *t = Transform::from_translation(eye).looking_to(fwd, up);
        let active = slicing.every_frame || (due && face.0 == next);
        if cam.is_active != active {
            cam.is_active = active;
        }
        // camera_system computes the target only on change: it never saw the camera added.
        if cam.computed.target_info.is_none() {
            proj.set_changed();
        }
        commands.entity(e).remove::<Disabled>();
    }
    if due {
        slicing.next = (next + 1) % 6;
    }
    let rendering = slicing.every_frame || due;
    if targets.rendering != rendering {
        targets.rendering = rendering;
    }
}

/// Bevy fits cascades for every camera; the faces render unshadowed (the RRP pass gets no
/// shadow for them), so their shadow passes draw nothing.
pub fn drop_shadow_casters(
    cams: Query<Entity, With<ProbeCamera>>,
    mut lights: Query<&mut CascadesVisibleEntities>,
) {
    for mut vis in &mut lights {
        for e in &cams {
            if let Some(lists) = vis.entities.get_mut(&e) {
                lists.iter_mut().for_each(|l| l.entities.clear());
            }
        }
    }
}

/// What only the faces see (their views and cascades) minus the main camera's view and cascades.
/// Runs before `drop_shadow_casters` empties the faces' cascade lists.
pub fn collect_probe_only(
    mut only: ResMut<ProbeOnlyVisible>,
    probes: Query<(Entity, &VisibleEntities), With<ProbeCamera>>,
    main: Query<(Entity, &VisibleEntities), MainCamera>,
    lights: Query<&CascadesVisibleEntities>,
) {
    let mesh = TypeId::of::<Mesh3d>();
    let casters = |cam: Entity| {
        lights
            .iter()
            .filter_map(move |l| l.entities.get(&cam))
            .flat_map(|lists| lists.iter().flat_map(|l| l.entities.iter().copied()))
    };
    only.0.clear();
    for (cam, v) in &probes {
        only.0.extend(v.iter(mesh).copied().chain(casters(cam)));
    }
    for (cam, v) in &main {
        for e in v.iter(mesh).copied().chain(casters(cam)) {
            only.0.remove(&e);
        }
    }
}

type Untagged = Without<RenderLayers>;

/// Terrain and the prefab draws on a masked Unity layer join the probe's layer (shadow-only
/// draws already have a layer). MeshLOD objects stay out: vanilla's captured cube has none of
/// spawn_square's containers and walls (all World + MeshLOD) but its terrain, rocks and trees;
/// the mechanism (occludee culling? RenderDynamicObjects off?) is untraced.
pub fn tag_probe_visible(
    mut commands: Commands,
    draws: Query<(Entity, &UnityLayer), (Added<DrawOrigin>, Untagged)>,
    terrain: Query<Entity, (Added<MeshMaterial3d<TerrainMaterial>>, Untagged)>,
) {
    let seen = draws
        .iter()
        .filter(|(_, l)| !l.mesh_lod && l.layer < 32 && CULLING_MASK & (1 << l.layer) != 0)
        .map(|(e, _)| e);
    for e in seen.chain(terrain.iter()) {
        // Terrain patches can be despawned before the command applies (live LOD reselect).
        commands.entity(e).try_insert(RenderLayers::from_layers(&[0, LAYER]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each face's camera right is minus the cube's +u axis (the mirror `assemble` undoes).
    #[test]
    fn faces_are_mirrored_cube_faces() {
        let du = [Vec3::NEG_Z, Vec3::Z, Vec3::X, Vec3::X, Vec3::X, Vec3::NEG_X];
        for (f, u) in du.iter().enumerate() {
            let (fwd, up) = face_basis(f);
            let right = Transform::IDENTITY.looking_to(fwd, up).right().as_vec3();
            assert!(right.distance(-*u) < 1e-5, "face {f}: right {right}");
        }
    }
}
