//! `DroppedItem.CheckValidPosition` and the underwater work queue.

use super::dropped_item::{DroppedItem, add};

/// A `GamePhysics.TraceRealm` hit: whether the hit collider has a rigidbody, and whether its
/// entity (or its root parent) is this item's parent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TraceHit {
    pub rigidbody: bool,
    pub same_parent: bool,
}

/// What `DroppedItem.PostInitShared` sets up server side (the world model is the client's).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PostInit {
    pub collider: Option<super::dropped_item::ChildCollider>,
    pub parented: bool,
    pub physics_sleep: f32,
    pub in_water: bool,
}

impl DroppedItem {
    /// port: DroppedItem.PostInitShared — the collider (and OnParented when parented), a new
    /// rigidbody, then the position/underwater checks. TODO(exact): needs
    /// BaseEntity.PostInitShared; the world-model prefab and Buoyancy hookup are not modelled.
    #[crate::probe::hit]
    pub fn post_init_shared(&mut self, g: &crate::item::graph::ItemGraph, p: PostInit, check: impl FnOnce(&mut Self)) {
        self.child_collider = p.collider;
        if let Some(c) = p.collider {
            if p.parented && !self.stuck_in_something() {
                self.has_last_pos = false;
            }
            self.original_layer = c.layer;
        }
        self.rb = Some(super::dropped_item::Body::default());
        self.setup_rigidbody(g, p.physics_sleep);
        self.has_last_pos = false;
        check(self);
        self.check_underwater_status(false, p.in_water, false);
        self.update_underwater_drag();
    }

    /// port: DroppedItem.DoServerDestroy — off the underwater queue after the base.
    /// TODO(exact): needs BaseEntity.DoServerDestroy.
    #[crate::probe::hit]
    pub fn do_server_destroy(&self, underwater_queue: &mut Vec<u64>) {
        underwater_queue.retain(|&e| e != self.entity);
    }

    /// port: DroppedItem.TransformChanged — `NpcFoodManager.Move(this)` after the base.
    /// TODO(exact): needs BaseEntity.TransformChanged; the live Move is animal::brain::food.
    #[crate::probe::hit]
    pub fn transform_changed(&self, g: &mut crate::item::graph::ItemGraph) {
        g.effects.push(crate::item::graph::Effect::Log(format!("NpcFoodManager.Move({})", self.entity)));
    }

    /// port: DroppedItem.SendSettledPosition — InvalidateNetworkCache, SendNetworkUpdate_Position.
    #[crate::probe::hit]
    pub fn send_settled_position(&self, g: &mut crate::item::graph::ItemGraph) {
        g.effects.push(crate::item::graph::Effect::InvalidateNetworkCache(self.entity));
        // TODO(exact): SendNetworkUpdate_Position has no effect variant; the full update stands in.
        g.effects.push(crate::item::graph::Effect::SendNetworkUpdate(self.entity));
    }

    /// port: DroppedItem.CheckValidPosition — a cast from the last good collider centre to the
    /// current one (world space); a hit snaps back to the last good local pose. `parent` = the
    /// parent's id; `to_world` its local-to-world point transform. Returns the pose to restore.
    #[crate::probe::hit]
    pub fn check_valid_position(
        &mut self,
        local_pose: ([f32; 3], [f32; 4]),
        parent: u64,
        centre: [f32; 3],
        to_world: Option<&dyn Fn([f32; 3]) -> [f32; 3]>,
        mut trace: impl FnMut([f32; 3], [f32; 3], f32) -> Option<TraceHit>,
    ) -> Option<([f32; 3], [f32; 4])> {
        self.child_collider?;
        let rb = self.rb?;
        let (mut v, mut last) = (centre, self.last_good_collider_centre);
        let has_parent = parent != 0;
        if has_parent != self.had_parent || parent != self.parent_ref {
            self.has_last_pos = false;
        }
        self.had_parent = has_parent;
        self.parent_ref = parent;
        if let Some(f) = to_world.filter(|_| has_parent) {
            v = f(v);
            last = f(last);
        }
        let d = [v[0] - last[0], v[1] - last[1], v[2] - last[2]];
        let mag = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        // TODO(exact): Vector3.normalized's 1e-5 cutoff.
        let dir = if mag > 1e-5 { [d[0] / mag, d[1] / mag, d[2] / mag] } else { [0.0; 3] };
        let hit = if self.has_last_pos { trace(last, dir, mag) } else { None };
        let Some(hit) = hit else {
            self.last_good_collider_centre = centre;
            self.last_good_pos = local_pose.0;
            self.last_good_rot = local_pose.1;
            self.has_last_pos = true;
            return None;
        };
        let restore = (add(self.last_good_pos, [0.0, 0.05, 0.0]), self.last_good_rot);
        if rb.kinematic {
            return Some(restore);
        }
        if has_parent && hit.rigidbody {
            if hit.same_parent {
                self.become_inactive(false);
            }
        } else if let Some(b) = self.rb.as_mut() {
            b.velocity = [0.0; 3];
            b.angular_velocity = [0.0; 3];
        }
        Some(restore)
    }
}


/// port: DroppedItem.DroppedItemUnderwaterQueue.RunJob — `CheckUnderwaterStatus(true)`.
#[crate::probe::hit]
pub fn underwater_queue_run_job(item: Option<&mut DroppedItem>, in_water: bool, splash_valid: bool) -> bool {
    item.is_some_and(|d| d.check_underwater_status(true, in_water, splash_valid))
}
