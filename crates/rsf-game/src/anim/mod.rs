//! Skinned draws and Animators. Bevy skins on the GPU from the bone entities' global transforms
//! (`SkinnedMesh`, attached in `spawn`). Each Animator runs `rsf_assets::anim::Animator` (the
//! controller interpreter, Unity space); drivers set its parameters first (`locomotion`,
//! `montage`), then [`pose`] steps it and writes the blended pose into the bones' local
//! transforms. docs/client/ANIMATION.md.

pub mod demo;
pub mod locomotion;
pub mod montage;
pub mod spawn;

use crate::convert;
use crate::umath;
use crate::prefab::animator::AnimatorDef;
use bevy::prelude::*;
use rsf_assets::anim::{Animator, Mixer, Property, Sample};
use std::sync::Arc;

pub struct AnimPlugin;

/// Drivers write parameters and montage requests, then the pose is evaluated.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum AnimSet {
    Drive,
    Pose,
}

impl Plugin for AnimPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<spawn::SkinCache>()
            .init_resource::<montage::PendingMontages>()
            .configure_sets(Update, (AnimSet::Drive, AnimSet::Pose).chain())
            .add_systems(
                Update,
                (
                    (locomotion::drive_locomotion, montage::apply_montages).in_set(AnimSet::Drive),
                    pose.in_set(AnimSet::Pose),
                ),
            );
    }
}

/// One Animator instance: its interpreter and the entities it poses.
#[derive(Component)]
pub struct AnimatorPlayer {
    pub def: Arc<AnimatorDef>,
    pub anim: Animator,
    /// Per prefab node, its entity and prefab (rest) pose; only driven nodes are filled.
    pub bones: Vec<Option<(Entity, Transform)>>,
    /// The prefab instance root (the network entity's own entity).
    pub root: Entity,
}

/// Writes one blended channel, `w` of the way from the rest pose (properties no clip drives
/// this frame return to it, as with Unity's write defaults).
fn apply(t: &mut Transform, rest: &Transform, property: Property, v: [f32; 4], w: f32) {
    let [x, y, z, q] = v;
    let w = w.min(1.0);
    match property {
        Property::Position => {
            let p = Vec3::from_array(convert::position([x, y, z]));
            t.translation = umath::lerp(rest.translation, p, w);
        }
        Property::Rotation => {
            let r = convert::rotation([x, y, z, q]).normalize();
            t.rotation = umath::slerp(rest.rotation, r, w);
        }
        Property::Scale => t.scale = umath::lerp(rest.scale, Vec3::new(x, y, z), w),
        Property::Euler => t.rotation = umath::slerp(rest.rotation, convert::euler_degrees([x, y, z]), w),
    }
}

pub fn pose(
    time: Res<Time>,
    mut players: Query<&mut AnimatorPlayer>,
    mut bones: Query<&mut Transform>,
    mut scratch: Local<(Vec<Sample>, Mixer)>,
) {
    let (samples, mixer) = &mut *scratch;
    for mut p in &mut players {
        let p = &mut *p;
        p.anim.step(time.delta_secs());
        p.anim.samples(samples);
        mixer.clear();
        for s in samples.iter() {
            if let Some(Some(b)) = p.def.clips.get(s.clip as usize) {
                mixer.add_clip(&b.clip, s.time, s.weight, &b.targets);
            }
        }
        for &(node, property) in &p.def.driven {
            let Some((e, rest)) = p.bones[node] else { continue };
            let Ok(mut t) = bones.get_mut(e) else { continue };
            let (v, w) = mixer.get(node, property).unwrap_or(([0.0; 4], 0.0));
            apply(&mut t, &rest, property, v, w);
        }
    }
}
