//! The AntiHack finalize of a parented player. Vanilla keeps the tick path in the parent's space
//! and its checks transform it through the parent's `localToWorldMatrix` (AntiHack's
//! `Matrices`); here the checks run on a world copy and the verdict comes back in local space.

use bevy_ecs::prelude::*;
use rsf_antihack::path::TickPath;
use rsf_antihack::{AntiHackState, ForceRpc, Outcome, PositionChange};
use rsf_physics::Vec3 as PVec3;

use super::{Parent, to_local, to_world};

/// What `into_world` replaced, to restore the local view after the finalize.
pub struct LocalView {
    parent: Parent,
    path: TickPath,
}

/// Swaps the state's local tick path for its world image; `None` when unparented.
pub fn into_world(world: &World, parent: Option<Parent>, state: &mut AntiHackState) -> Option<LocalView> {
    let parent = parent?;
    let points: Vec<PVec3> = state.path.points().iter().map(|&p| to_world(world, parent.entity, p)).collect();
    let path = std::mem::replace(&mut state.path, TickPath::from_points(&points));
    Some(LocalView { parent, path })
}

impl LocalView {
    /// port: BasePlayer.ServerFinalizePlayers in local space: a valid move ends at the local path's
    /// end, the path restarts there (else at `PlayerLocalPos`) and `ForcePositionToParentOffset`
    /// carries the local position; `ForcePositionTo` (the flyhack rewind) stays world.
    #[crate::probe::hit]
    pub fn restore(self, world: &World, state: &mut AntiHackState, out: &mut Outcome) {
        let restart = if out.change == PositionChange::Valid { self.path.end() } else { self.parent.local };
        if out.change == PositionChange::Valid {
            out.position = restart;
        } else {
            out.position = to_local(world, self.parent.entity, out.position);
        }
        for f in out.forces.iter_mut().filter(|f| f.rpc == ForceRpc::PositionToParentOffset) {
            f.pos = restart;
        }
        state.path.reset(restart);
    }
}
