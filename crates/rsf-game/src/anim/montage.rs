//! Animal montage RPCs, as `NPCAnimController.OnRpcMessage` handles them
//! (docs/archive/il2cpp/animal-animation.md §3): `CL_PlayMontageDelayed` cross-fades layer 0 to
//! the named state after the interpolation delay (a newer one replaces a pending one),
//! `CL_PlayAdditiveMontage` cross-fades layer 1 at once, `CL_StopMontage` cancels the pending
//! one and cross-fades to `Locomotion`. Every fade is 0.25 s in fixed time.

use super::AnimatorPlayer;
use bevy::prelude::*;
use rsf_assets::anim::crc32;

const FADE_SECONDS: f32 = 0.25;
/// `BaseEntity`'s interpolation delay for a normal local player (the "Delayed" in the RPC).
const DELAY_SECONDS: f32 = 0.1;
/// A request for an instance whose prefab has not spawned yet is kept this long past due.
const KEEP_SECONDS: f32 = 2.0;
const LOCOMOTION: u32 = crc32("Locomotion");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MontageKind {
    /// `Animator.StringToHash` of a state name.
    Play(u32),
    Additive(u32),
    Stop,
}

/// Montage requests per instance root, with when they are due (real-time seconds).
#[derive(Resource, Default)]
pub struct PendingMontages(Vec<(Entity, MontageKind, f32)>);

impl PendingMontages {
    pub fn push(&mut self, root: Entity, kind: MontageKind, now: f32) {
        if matches!(kind, MontageKind::Play(_) | MontageKind::Stop) {
            self.0.retain(|(r, k, _)| !(*r == root && matches!(k, MontageKind::Play(_))));
        }
        let due = if matches!(kind, MontageKind::Play(_)) { now + DELAY_SECONDS } else { now };
        self.0.push((root, kind, due));
    }
}

fn start(p: &mut AnimatorPlayer, kind: MontageKind) {
    let (layer, hash) = match kind {
        MontageKind::Play(h) => (0, h),
        MontageKind::Additive(h) => (1, h),
        MontageKind::Stop => (0, LOCOMOTION),
    };
    // Gotcha: bear/wolf have one layer, so vanilla's additive call is an invalid-layer no-op.
    match p.anim.graph.find_state(layer, hash) {
        Some(s) => {
            debug!("{}: {kind:?} -> state {s} on layer {layer}", p.anim.graph.name);
            p.anim.cross_fade(layer, s, FADE_SECONDS, 0.0, true);
        }
        None => debug!("{}: no state #{hash:08x} on layer {layer}", p.anim.graph.name),
    }
}

pub fn apply_montages(
    time: Res<Time<Real>>,
    mut pending: ResMut<PendingMontages>,
    mut players: Query<&mut AnimatorPlayer>,
) {
    let now = time.elapsed_secs();
    if pending.0.is_empty() {
        return;
    }
    let mut left = Vec::new();
    for (root, kind, due) in std::mem::take(&mut pending.0) {
        if due > now {
            left.push((root, kind, due));
            continue;
        }
        let mut found = false;
        for mut p in players.iter_mut().filter(|p| p.root == root) {
            start(&mut p, kind);
            found = true;
        }
        if !found && now - due < KEEP_SECONDS {
            left.push((root, kind, due));
        }
    }
    pending.0 = left;
}
