//! Main world -> render world: each camera's visible translated draws, the frame's lighting
//! inputs, and for skinned draws their joints, skinned by the pre-pass before any view draws.

use super::XlateDraw;
use super::cache::{Cache, Item};
use super::globals::Frame;
use super::skin::{self, SkinItem, Skins, XlateSkin};
use crate::rrp::RrpInputs;
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::VisibleEntities;
use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use bevy::render::Extract;
use bevy::render::renderer::{RenderDevice, RenderQueue};
use std::any::TypeId;
use std::collections::HashMap;

#[derive(Resource)]
pub struct Extracted {
    pub items: Vec<Item>,
    /// Per camera (main-world entity): the items its own visibility pass kept.
    pub visible: HashMap<Entity, Vec<usize>>,
    pub frame: Frame,
}

impl Default for Extracted {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            visible: HashMap::new(),
            frame: Frame::DARK,
        }
    }
}

fn frame(seconds: f32, inputs: Option<&RrpInputs>) -> Frame {
    let Some(p) = inputs.map(|i| &i.params) else {
        return Frame { seconds, ..Frame::DARK };
    };
    Frame {
        seconds,
        sh: p.sh,
        light_dir: Vec3::new(p.sun_dir.x, p.sun_dir.y, -p.sun_dir.z),
    }
}

type Draws = (
    &'static GlobalTransform,
    &'static Mesh3d,
    &'static XlateDraw,
    Option<(&'static XlateSkin, &'static SkinnedMesh)>,
    Option<&'static Aabb>,
);

/// What Unity sorts a renderer by: the centre of its bounds (the mesh's, placed).
fn sort_centre(transform: &GlobalTransform, bounds: Option<&Aabb>) -> Vec3 {
    bounds.map_or(transform.translation(), |b| transform.transform_point(b.center.into()))
}

/// Each camera's translated draws, from the list Bevy's visibility pass made for it (frustum and
/// render layers): a draw only the sun's cascades or another camera see is not drawn here.
pub fn extract(
    mut out: ResMut<Extracted>,
    mut cache: ResMut<Cache>,
    draws: Extract<Query<Draws>>,
    (transforms, bind_poses): (Extract<Query<&GlobalTransform>>, Extract<Res<Assets<SkinnedMeshInverseBindposes>>>),
    cameras: Extract<Query<(Entity, &VisibleEntities), With<Camera3d>>>,
    time: Extract<Res<Time>>,
    inputs: Extract<Option<Res<RrpInputs>>>,
) {
    cache.frame += 1;
    let out = &mut *out;
    out.frame = frame(time.elapsed_secs(), inputs.as_deref());
    out.items.clear();
    out.visible.clear();
    let mut index: HashMap<Entity, Option<usize>> = HashMap::new();
    for (camera, seen) in &cameras {
        let mut list = Vec::new();
        for &entity in seen.get(TypeId::of::<Mesh3d>()) {
            let Ok((transform, mesh, draw, skinned, bounds)) = draws.get(entity) else {
                continue;
            };
            let at = *index.entry(entity).or_insert_with(|| {
                let skin = match skinned {
                    // A rig that is not whole yet draws nothing this frame.
                    Some((streams, rig)) => Some(SkinItem {
                        streams: streams.0.clone(),
                        joints: skin::joint_matrices(rig, &bind_poses, &transforms)?,
                    }),
                    None => None,
                };
                out.items.push(Item {
                    entity,
                    centre: sort_centre(transform, bounds),
                    world: if skin.is_some() { Mat4::IDENTITY } else { transform.to_matrix() },
                    mesh: mesh.id(),
                    source: draw.0.clone(),
                    skin,
                });
                Some(out.items.len() - 1)
            });
            list.extend(at);
        }
        if !list.is_empty() {
            out.visible.insert(camera, list);
        }
    }
}

pub fn skin_draws(extracted: Res<Extracted>, cache: Res<Cache>, mut skins: ResMut<Skins>, device: Res<RenderDevice>, queue: Res<RenderQueue>) {
    let items = extracted.items.iter().filter_map(|i| Some((i.entity, i.skin.as_ref()?)));
    skins.run(device.wgpu_device(), &queue, cache.frame, items);
}
