//! Binding the agent to a navmesh: `TryBindNavmesh`, `OnEnable`, and `EnsureAnchorValid`'s rebind.
//! `BindNavmeshAt` (which mesh: an independent one at the owner's position, else the default) is
//! the host's: with `defer_rebind` set, an anchor loss stops the tick at vanilla's `TryBindNavmesh`
//! (`rebind_pending`) and [`Agent::finish_rebind`] resumes it on the mesh the host bound.

use rsf_nav::NavMesh;

use super::space::{self, NavSpace};
use super::tick::Frame;
use super::Agent;
use crate::math::{self, V3};

impl Agent {
    /// port: Rust.Ai.Gen2.RustNavMeshAgent.TryBindNavmesh
    pub(super) fn try_bind(&mut self, nav: &NavMesh) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.TryBindNavmesh");
        self.bind_on(Some(nav));
    }

    /// `TryBindNavmesh` after `BindNavmeshAt` picked `nav` (None: no mesh there, nothing samples).
    fn bind_on(&mut self, nav: Option<&NavMesh>) {
        self.seen_tiles = -1;
        self.stamp = 0;
        self.anchor_data = -1;
        self.next = space::to_nav(self.space.as_ref(), self.position);
        let hit = nav.and_then(|nav| self.sample_inner(nav, self.next, 10.0, true));
        if let Some((h, _)) = hit {
            self.next = h;
        }
        self.anchor(hit.map_or(0, |h| h.1), self.next);
        self.prev = self.next;
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.AnchorCorridor
    pub(super) fn anchor(&mut self, poly: u64, pos: V3) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.AnchorCorridor");
        self.corridor.reset(poly, pos);
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.SyncWorldPosWithNavPos
    /// A swimmer's height is the water's: its sync waits for [`Agent::settle`].
    pub(super) fn sync_world(&mut self) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.SyncWorldPosWithNavPos");
        if self.p.update_position && self.p.can_swim {
            self.unsynced = true;
        } else if self.p.update_position {
            self.position = space::to_world(self.space.as_ref(), math::add(self.next, [0.0, self.p.base_offset, 0.0]));
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.OnEnable
    /// Re-enabled with the owner's transform at `position`: rebinds there (on `nav`, in `space`, as
    /// the host's `BindNavmeshAt` chose), not at the old `next`.
    pub fn enable(&mut self, nav: &NavMesh, position: V3, space: Option<NavSpace>) {
        self.position = position;
        self.space = space;
        self.try_bind(nav);
        self.sync_world();
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.RebindAgentsAfterNavmeshSwap
    /// A save-loaded owner's agent: `SaveRestore.Load` spawns it before the navmesh loads, so
    /// `OnEnable` binds nothing and syncs the owner to `position` + `baseOffset`; the swap's rebind
    /// samples only `next` and resets the path, leaving the owner off the sampled height.
    pub fn loaded(nav: &NavMesh, p: super::Params, position: V3, rotation: super::burst::Quat) -> Self {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.RebindAgentsAfterNavmeshSwap");
        let mut a = Self::new(nav, p, position, rotation);
        a.position = math::add(position, [0.0, a.p.base_offset, 0.0]);
        a.reset_path();
        a
    }

    /// `EnsureAnchorValid` from its `TryBindNavmesh` on: binds on `nav` (in `space`), resets the
    /// path and syncs the owner; a deferred tick then finishes ([`Agent::resume_tick`]).
    pub fn finish_rebind(&mut self, nav: Option<&NavMesh>, space: Option<NavSpace>) {
        self.rebind_pending = false;
        self.space = space;
        self.bind_on(nav);
        self.reset_path();
        if self.current_poly() != 0 && !self.paused {
            self.sync_world();
        }
    }

    /// The rest of a tick stopped by a deferred rebind (only the no-path branch rebinds).
    pub fn resume_tick(&mut self, nav: Option<&NavMesh>, space: Option<NavSpace>, fr: Frame) {
        self.finish_rebind(nav, space);
        self.idle_speed(fr);
        self.prev = self.next;
    }
}
