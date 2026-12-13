//! Skinned draws of translated passes: the joints of each visible one are extracted, a compute
//! pre-pass writes its finished vertices (Bevy world space, Unity's tangent sign), and the draw
//! reads them with an identity object matrix. Bevy's own skinning keeps serving our passes
//! (shadow caster, fallback). docs/client/MATERIALS-XLATE.md § Skinned.

pub mod gpu;
pub mod load;
pub mod streams;

use bevy::mesh::skinning::{SkinnedMesh, SkinnedMeshInverseBindposes};
use bevy::prelude::*;
use gpu::{Skinned, Skinner};
use rsf_shader_xlate::gpu::wgpu;
use std::collections::HashMap;
use std::sync::Arc;
use streams::SkinStreams;

/// The bind pose of a skinned [`super::XlateDraw`].
#[derive(Component, Clone)]
pub struct XlateSkin(pub Arc<SkinStreams>);

/// A skinned translated draw this frame.
pub struct SkinItem {
    pub streams: Arc<SkinStreams>,
    /// World from bind pose, per bone: what Bevy's skinning uploads.
    pub joints: Vec<[f32; 16]>,
}

/// None while a joint entity or the bind poses are missing.
pub fn joint_matrices(
    skin: &SkinnedMesh,
    poses: &Assets<SkinnedMeshInverseBindposes>,
    transforms: &Query<&GlobalTransform>,
) -> Option<Vec<[f32; 16]>> {
    let inverse = poses.get(&skin.inverse_bindposes)?;
    let joint = |(entity, inverse): (&Entity, &Mat4)| Some((transforms.get(*entity).ok()?.to_matrix() * *inverse).to_cols_array());
    skin.joints.iter().zip(inverse.iter()).map(joint).collect()
}

struct Target {
    skinned: Skinned,
    streams: usize,
    seen: u64,
}

/// Render-world buffers of the pre-pass: a bind pose per submesh, a target per draw.
#[derive(Resource, Default)]
pub struct Skins {
    skinner: Option<Skinner>,
    bind: HashMap<usize, wgpu::Buffer>,
    targets: HashMap<Entity, Target>,
}

fn key(streams: &Arc<SkinStreams>) -> usize {
    Arc::as_ptr(streams) as usize // as-ok: pointer identity
}

impl Skins {
    /// The finished vertices of `entity`, skinned in `frame`.
    pub fn vertices(&self, entity: Entity, frame: u64) -> Option<&wgpu::Buffer> {
        self.targets.get(&entity).filter(|t| t.seen == frame).map(|t| &t.skinned.vertices)
    }

    /// Skins every item and submits the pass, ahead of the frame's draws.
    pub fn run<'a>(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, frame: u64, items: impl Iterator<Item = (Entity, &'a SkinItem)>) {
        let mut items = items.peekable();
        if items.peek().is_none() {
            return;
        }
        let Self { skinner, bind, targets } = self;
        let skinner = skinner.get_or_insert_with(|| Skinner::new(device));
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("xlate skin") });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("xlate skin"),
                timestamp_writes: None,
            });
            for (entity, item) in items {
                let streams = key(&item.streams);
                if targets.get(&entity).is_some_and(|t| t.streams != streams) {
                    targets.remove(&entity);
                }
                let target = targets.entry(entity).and_modify(|t| t.seen = frame).or_insert_with(|| {
                    let bind = bind.entry(streams).or_insert_with(|| gpu::bind_buffer(device, &item.streams));
                    Target {
                        skinned: skinner.target(device, &item.streams, bind, item.joints.len()),
                        streams,
                        seen: frame,
                    }
                });
                skinner.skin(queue, &mut pass, &target.skinned, &item.joints);
            }
        }
        queue.submit([encoder.finish()]);
    }

    /// Drops targets not skinned since frame `old`, and bind poses no target uses.
    pub fn sweep(&mut self, old: u64) {
        self.targets.retain(|_, t| t.seen >= old);
        let targets = &self.targets;
        self.bind.retain(|k, _| targets.values().any(|t| t.streams == *k));
    }
}
