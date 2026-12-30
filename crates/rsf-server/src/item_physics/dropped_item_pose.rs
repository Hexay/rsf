//! `DroppedItem.PostInitShared`'s state, its settled position and the underwater work queue.

use super::dropped_item::DroppedItem;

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
}

/// port: DroppedItem.DroppedItemUnderwaterQueue.RunJob — `CheckUnderwaterStatus(true)`.
#[crate::probe::hit]
pub fn underwater_queue_run_job(item: Option<&mut DroppedItem>, in_water: bool, splash_valid: bool) -> bool {
    item.is_some_and(|d| d.check_underwater_status(true, in_water, splash_valid))
}
