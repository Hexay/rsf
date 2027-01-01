//! `RustNavMeshAgent.Move` for one agent outside the batched engine (moves.rs `move_by`) whose
//! rotation the move leaves alone: paused, or facing an `overrideDirectionWS`.

use rsf_nav::NavMesh;

use super::{Agent, burst};
use crate::math::V3;

impl Agent {
    /// port: Rust.Ai.Gen2.RustNavMeshAgent.Move
    /// `delta` in nav space; false: the anchor was off the mesh, so the agent rebound and stayed.
    pub fn shift(&mut self, nav: &NavMesh, delta: V3) -> bool {
        if (!self.following || self.seen_tiles != nav.change_version()) && !nav.is_valid_poly(self.current_poly()) {
            self.try_bind(nav);
            self.reset_path();
            return false;
        }
        let doors = self.npc_doors();
        let target = burst::add(self.next, delta);
        let moved = match self.pending_optimize.take() {
            Some(opt) => nav.corridor_optimize_and_move(&mut self.corridor, opt, 20.0, target, doors),
            None => nav.corridor_move(&mut self.corridor, target, doors).map(|(p, _)| p),
        };
        match moved {
            Some(p) => self.next = p,
            None if self.following => self.reset_path(),
            None => {}
        }
        self.cached_forward = None;
        self.sync_world();
        true
    }
}
