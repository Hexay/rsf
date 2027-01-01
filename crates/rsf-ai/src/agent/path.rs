//! Planning: sampling, `SetDestination` (moving-target patch, full plan), `SetPath`, anchoring.

use rsf_nav::NavMesh;

use super::{Agent, Gait, NavPath};
use crate::math::{self, V3};

/// `SetDestinationWithParams`' optional parameters (None = keep the agent's).
#[derive(Debug, Clone, Copy, Default)]
pub struct DestParams {
    pub gait: Option<Gait>,
    pub acceleration: Option<f32>,
    pub deceleration: Option<f32>,
    /// `currentDeviation` (the steering's `AngleAxis` turn near the destination).
    pub deviation: Option<f32>,
    /// `desiredSwimDepth.Value`.
    pub swim_depth: Option<f32>,
    pub stopping: Option<f32>,
}

impl Agent {
    /// `SamplePositionInternal` (extents `maxDistance` on each axis).
    pub(super) fn sample_inner(&self, nav: &NavMesh, p: V3, max: f32, gated: bool) -> Option<(V3, u64)> {
        nav.sample_position(p, [max; 3], gated, self.npc_doors())
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.SamplePositionPoly
    pub fn sample_poly(&mut self, nav: &NavMesh, p: V3, max: f32, gated: bool) -> Option<(V3, u64)> {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.SamplePositionPoly");
        let hit = self.sample_inner(nav, p, max, gated)?;
        if max > 1.0 && (f64::from(hit.0[1]) - f64::from(p[1])).abs() as f32 > 1.0 {
            // the GamePhysics ground trace and its 1 m re-sample
            self.unported("SamplePositionPoly: SampleGroundPositionWithPhysics");
        }
        Some(hit)
    }

    /// `SamplePosition(positionNS, out hit, maxDistance)`.
    pub fn sample(&mut self, nav: &NavMesh, p: V3, max: f32) -> Option<V3> {
        self.sample_poly(nav, p, max, false).map(|h| h.0)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.FindClosestEdge(NavVector3,NavHit)
    /// `hitNS.position`.
    pub fn closest_edge(&self, nav: &NavMesh, p: V3) -> Option<V3> {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.FindClosestEdge");
        nav.distance_to_wall(&mut 0, p, 10.0, self.npc_doors())
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.EnsureAnchorValid
    /// `defer`: the tick's call, whose rebind the host may resolve (bind.rs).
    pub(super) fn ensure_anchor_valid(&mut self, nav: &NavMesh, defer: bool) {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.EnsureAnchorValid");
        let poly = self.current_poly();
        if poly != 0 && nav.is_valid_poly(poly) {
            return;
        }
        match self.sample_poly(nav, self.next, 2.5, true).filter(|h| h.1 != 0) {
            Some((h, p)) => {
                self.next = h;
                self.anchor(p, h);
                self.prev = h;
                self.reset_path();
            }
            None if defer && self.defer_rebind => {
                self.rebind_pending = true;
                return;
            }
            None => {
                self.try_bind(nav);
                self.reset_path();
            }
        }
        if self.current_poly() != 0 && !self.paused {
            self.sync_world();
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.CalculatePath(NavVector3,RustNavMeshPath)
    pub fn calculate_path(&mut self, nav: &NavMesh, target: V3) -> Option<NavPath> {
        self.ensure_anchor_valid(nav, false);
        let mut start = self.current_poly();
        self.plan(nav, &mut start, self.next, target)
    }

    fn plan(&self, nav: &NavMesh, start: &mut u64, from: V3, to: V3) -> Option<NavPath> {
        let p = nav.calculate_path(start, from, to, self.npc_doors())?;
        Some(NavPath { corners: p.corners, polys: p.polys, complete: !p.partial })
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.SetDestinationWithParams(NavVector3,bool,Speeds?,float?,float?,float?,float?,float?)
    pub fn set_destination_with(&mut self, nav: &NavMesh, target: V3, auto_braking: bool, d: DestParams, time: f32) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.SetDestinationWithParams");
        if !self.set_destination(nav, target, time) {
            return false;
        }
        self.auto_braking = auto_braking;
        self.stopping_override = d.stopping.unwrap_or(-1.0);
        if let Some(g) = d.gait {
            self.set_gait(g);
        }
        if let Some(a) = d.acceleration {
            self.set_acceleration(a);
        }
        if let Some(x) = d.deceleration {
            self.deceleration = x;
        }
        if let Some(x) = d.deviation {
            self.deviation = x;
        }
        if let Some(x) = d.swim_depth {
            self.ext.desired_swim_depth = x;
        }
        true
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.set_autoBraking
    pub fn set_auto_braking(&mut self, on: bool) {
        self.auto_braking = on;
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.set_acceleration
    pub fn set_acceleration(&mut self, v: f32) {
        self.acceleration = v;
        if self.p.let_unity_move {
            self.deceleration = v;
        }
    }

    /// `_acceleration.Value = v`: the field, not the `acceleration` setter (no deceleration copy).
    pub fn set_acceleration_field(&mut self, v: f32) {
        self.acceleration = v;
    }

    /// `deceleration.Value = v`.
    pub fn set_deceleration(&mut self, v: f32) {
        self.deceleration = v;
    }

    /// `deceleration.Reset()`: the prefab's.
    pub fn reset_deceleration(&mut self) {
        self.deceleration = self.p.deceleration;
    }

    /// `currentDeviation = v`.
    pub fn set_deviation(&mut self, v: f32) {
        self.deviation = v;
    }

    /// Not vanilla: put at `pos` as if its last tick ended there. A bare `warp` leaves the previous
    /// position, and the next idle tick takes the jump for a frame's movement.
    pub fn place(&mut self, nav: &NavMesh, pos: V3) {
        self.warp(nav, pos);
        self.prev = self.next;
    }

    /// Not vanilla: `place` at `pos`, then the same destination re-pathed with the movement
    /// params the state set (a window's restore moves a mid-walk animal to its saved pose).
    pub fn relocate(&mut self, nav: &NavMesh, pos: V3, time: f32) {
        let dest = self.following.then(|| self.destination());
        let kept = (self.desired, self.acceleration, self.deceleration, self.auto_braking, self.stopping_override);
        self.place(nav, pos);
        if let Some(d) = dest
            && self.set_destination(nav, d, time)
        {
            (self.desired, self.acceleration, self.deceleration, self.auto_braking, self.stopping_override) = kept;
        }
    }

    /// Not vanilla: a fresh path from where it stands to `target`, keeping the movement params
    /// the state set (a restore pinning vanilla's recorded destination).
    pub fn retarget(&mut self, nav: &NavMesh, target: V3, time: f32) -> bool {
        let kept = (self.desired, self.acceleration, self.deceleration, self.auto_braking, self.stopping_override);
        let at = self.next;
        self.warp(nav, at);
        let ok = self.set_destination(nav, target, time);
        (self.desired, self.acceleration, self.deceleration, self.auto_braking, self.stopping_override) = kept;
        ok
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.SetDestination(NavVector3)
    pub fn set_destination(&mut self, nav: &NavMesh, target: V3, time: f32) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.SetDestination");
        if self.following && math::approx_eq(self.path.destination(), target) {
            return true;
        }
        if self.try_patch_moving_destination(nav, target, time) {
            return true;
        }
        match self.calculate_path(nav, target) {
            Some(p) if p.complete => self.set_path(nav, p, time),
            _ => false,
        }
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.TryPatchMovingDestination
    fn try_patch_moving_destination(&mut self, nav: &NavMesh, target: V3, time: f32) -> bool {
        if (f64::from(time) - f64::from(self.last_full_plan)) as f32 >= 1.0 {
            return false;
        }
        let following = self.following;
        if following {
            if !self.path.complete || self.path.corners.is_empty() || math::distance(self.path.destination(), target) > 3.0 {
                return false;
            }
        } else {
            let poly = self.current_poly();
            if poly == 0 || math::distance(self.next, target) > 3.0 {
                return false;
            }
            self.anchor(poly, self.next);
        }
        let doors = self.npc_doors();
        let Some(got) = nav.corridor_move_target(&mut self.corridor, target, doors) else { return false };
        let d = math::sub(got, target);
        if d[0].abs() > 0.5 || d[1].abs() > 2.0 || d[2].abs() > 0.5 {
            return false;
        }
        if following {
            if let Some(last) = self.path.corners.last_mut() {
                *last = got;
            }
        } else {
            self.path = NavPath { corners: vec![self.next, got], polys: Vec::new(), complete: true };
        }
        self.following = true;
        self.dirty = true;
        self.stopped = false;
        true
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.SetPath
    pub fn set_path(&mut self, nav: &NavMesh, mut p: NavPath, time: f32) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.SetPath");
        let poly = self.current_poly();
        if p.polys.first().is_none_or(|&f| f != poly) {
            let mut start = poly;
            match self.plan(nav, &mut start, self.next, p.destination()) {
                Some(s) if s.complete => p = s,
                _ => {
                    self.reset_path();
                    return false;
                }
            }
        }
        self.corridor.set_path(&p.polys, p.destination());
        self.last_valid_path.clone_from(&p.corners);
        self.path = p;
        self.following = true;
        self.dirty = true;
        self.stopped = false;
        self.last_full_plan = time;
        true
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.get_remainingDistance — the new-navmesh branch.
    /// Along the steering corners, else the path's length (`GetPathLength`); 0 without a path.
    pub fn remaining_distance(&self) -> f32 {
        if !self.following {
            return 0.0;
        }
        if !self.corners.is_empty() {
            return self.remaining_along_corners();
        }
        self.path.corners.windows(2).fold(0.0, |s, c| s + math::distance(c[0], c[1]))
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.SampleConnectedPositions(NavVector3,float,float,int,List<NavVector3>,float)
    /// The centre overload, its angle already drawn; None = none found.
    pub fn donut(&self, nav: &NavMesh, center: V3, max: f32, min: f32, angle: f32, count: i32) -> Option<Vec<V3>> {
        let poly = self.current_poly();
        let mut start = if poly != 0 && math::distance(center, self.next) <= max { poly } else { 0 };
        let pts = nav.donut_points(&mut start, center, max, min, angle, count.max(0) as usize, self.npc_doors());
        (!pts.is_empty()).then_some(pts)
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.CanReach(NavVector3,bool)
    /// (`SampleReachTarget`: the 2 m sample must lie within 1 m in XZ, 0.35 m when well below.)
    /// `update_last_valid_path`: the computed path's corners replace `lastValidPath`, complete or not.
    pub fn can_reach(&mut self, nav: &NavMesh, target: V3, update_last_valid_path: bool) -> bool {
        let Some(h) = self.sample(nav, target, 2.0) else { return false };
        let lim = if target[1] - h[1] > 0.75 { 0.35 } else { 1.0 };
        if math::distance([h[0], 0.0, h[2]], [target[0], 0.0, target[2]]) > lim {
            return false;
        }
        let Some(p) = self.calculate_path(nav, h) else { return false };
        if update_last_valid_path {
            self.last_valid_path.clone_from(&p.corners);
        }
        p.complete
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.Raycast(NavVector3,out NavHit)
    /// From the next position on the current poly; true = the navmesh blocks the line.
    pub fn raycast_hits(&self, nav: &NavMesh, target: V3) -> bool {
        rsf_vectors::cover::hit("Rust.Ai.Gen2.RustNavMeshAgent.Raycast");
        let mut start = self.current_poly();
        nav.raycast(&mut start, self.next, target, self.npc_doors()).hit
    }

    /// port: Rust.Ai.Gen2.RustNavMeshAgent.Raycast(NavVector3,NavVector3,NavHit)
    /// From `start` with no start poly; the hit's position, None = the line is clear.
    pub fn raycast_between(&self, nav: &NavMesh, start: V3, end: V3) -> Option<V3> {
        let mut start_ref = 0;
        let r = nav.raycast(&mut start_ref, start, end, self.npc_doors());
        r.hit.then_some(r.position)
    }

    /// `destination`: the current path's (`CurPathNS.GetDestinationNS`), or `next` without one.
    pub fn destination(&self) -> V3 {
        if self.following { self.path.destination() } else { self.next }
    }
}
