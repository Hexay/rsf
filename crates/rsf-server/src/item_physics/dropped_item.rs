//! `DroppedItem`'s rigidbody state machine (active/inactive, underwater drag, valid-position
//! guard, mass). Unwired breadth-pass ports over plain state; physics queries are parameters.

use crate::item::graph::mods::ItemModKind;
use crate::item::graph::item_tree::DespawnVars;
use crate::item::graph::{ItemGraph, ItemRef};

/// `BaseEntity.Flags.Reserved1/2/3` as DroppedItem uses them.
pub const FLAG_STUCK: i32 = 0x80;
pub const FLAG_UNDERWATER: i32 = 0x100;
pub const FLAG_HOPPER_ANIMATING: i32 = 0x200;

/// `CollisionDetectionMode`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CollisionMode {
    #[default]
    Discrete,
    Continuous,
    ContinuousDynamic,
    ContinuousSpeculative,
}

/// The server `Rigidbody` fields DroppedItem sets.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Body {
    pub mass: f32,
    pub drag: f32,
    pub angular_drag: f32,
    pub kinematic: bool,
    pub sleeping: bool,
    pub collision: CollisionMode,
    pub sleep_threshold: f32,
    pub velocity: [f32; 3],
    pub angular_velocity: [f32; 3],
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct DroppedItem {
    pub entity: u64,
    pub item: Option<ItemRef>,
    /// `BaseEntity.flags`.
    pub flags: i32,
    pub rb: Option<Body>,
    pub original_collision_mode: CollisionMode,
    /// `childCollider`: present, its layer and bounds centre.
    pub child_collider: Option<ChildCollider>,
    pub original_layer: i32,
    pub has_last_pos: bool,
    pub had_parent: bool,
    pub parent_ref: u64,
    pub last_good_collider_centre: [f32; 3],
    pub last_good_pos: [f32; 3],
    pub last_good_rot: [f32; 4],
    pub prev_local_pos: [f32; 3],
    pub sync_position: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ChildCollider {
    pub layer: i32,
    pub enabled: bool,
    pub bounds_center: [f32; 3],
}

pub(super) fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

impl DroppedItem {
    /// port: DroppedItem.get_Rigidbody
    #[crate::probe::hit]
    pub fn rigidbody(&self) -> Option<&Body> {
        self.rb.as_ref()
    }

    /// port: DroppedItem.get_childCollider
    #[crate::probe::hit]
    pub fn child_collider(&self) -> Option<ChildCollider> {
        self.child_collider
    }

    /// port: DroppedItem.set_childCollider
    #[crate::probe::hit]
    pub fn set_child_collider(&mut self, c: Option<ChildCollider>) {
        self.child_collider = c;
    }

    /// port: DroppedItem.get_StuckInSomething
    #[crate::probe::hit]
    pub fn stuck_in_something(&self) -> bool {
        self.flags & FLAG_STUCK == FLAG_STUCK
    }

    /// port: DroppedItem.GetNetworkTime — `Time.fixedTime`.
    #[crate::probe::hit]
    pub fn network_time(&self, fixed_time: f32) -> f32 {
        fixed_time
    }

    /// port: DroppedItem.ShouldInheritNetworkGroup
    #[crate::probe::hit]
    pub fn should_inherit_network_group(&self) -> bool {
        false
    }

    /// port: DroppedItem.ShouldUpdateNetworkPosition
    #[crate::probe::hit]
    pub fn should_update_network_position(&self) -> bool {
        self.sync_position && self.rb.is_some_and(|b| !b.kinematic)
    }

    /// port: DroppedItem.GetDespawnDuration — the item's, else `Server.itemdespawn`.
    #[crate::probe::hit]
    pub fn despawn_duration(&self, g: &ItemGraph, d: DespawnVars) -> f32 {
        self.item.map_or(d.base, |i| g.item_despawn_duration(i, d))
    }

    /// port: DroppedItem.UpdateItemMass — the world model mass plus each content's scaled by
    /// the container mod's `worldWeightScale`, capped by `maxWeight`. TODO(exact): a contents
    /// item without ItemModContainer throws in vanilla.
    #[crate::probe::hit]
    pub fn update_item_mass(&mut self, g: &ItemGraph, weight: Option<(f32, f32)>) {
        let (Some(rb), Some(i)) = (self.rb.as_mut(), self.item) else { return };
        let Some(c) = g.item(i).contents else { return };
        let mut num = g.def(i).world_model_mass();
        let (scale, max_weight) = weight.unwrap_or((1.0, -1.0));
        for &ch in &g.container(c).item_list {
            num += g.def(ch).world_model_mass() * scale;
        }
        if weight.is_some() && max_weight > 0.0 {
            num = max_weight.min(num);
        }
        rb.mass = num;
    }

    /// The `(worldWeightScale, maxWeight)` of the item's ItemModContainer. TODO(exact): not in
    /// `ContainerMod` yet; (1, −1) = the component defaults.
    pub fn container_weight(g: &ItemGraph, i: ItemRef) -> Option<(f32, f32)> {
        g.def(i).mods.iter().find(|m| matches!(m.kind, ItemModKind::Container(_))).map(|_| (1.0, -1.0))
    }

    /// port: DroppedItem.SetupRigidbody — `physics_sleep` = `Physics.sleepThreshold`.
    #[crate::probe::hit]
    pub fn setup_rigidbody(&mut self, g: &ItemGraph, physics_sleep: f32) {
        let w = self.item.and_then(|i| Self::container_weight(g, i));
        self.update_item_mass(g, w);
        let Some(rb) = self.rb.as_mut() else { return };
        rb.drag = 0.1;
        rb.angular_drag = 0.1;
        rb.collision = CollisionMode::ContinuousSpeculative;
        self.original_collision_mode = rb.collision;
        rb.sleep_threshold = 0.05f32.max(physics_sleep);
    }

    /// port: DroppedItem.GetColliderCentre — bounds centre + 0.05 up, into the parent's local
    /// space when parented (`to_parent_local`).
    #[crate::probe::hit]
    pub fn collider_centre(&self, to_parent_local: Option<&dyn Fn([f32; 3]) -> [f32; 3]>) -> [f32; 3] {
        let v = add(self.child_collider.map_or([0.0; 3], |c| c.bounds_center), [0.0, 0.05, 0.0]);
        to_parent_local.map_or(v, |f| f(v))
    }

    /// port: DroppedItem.UpdateUnderwaterDrag
    #[crate::probe::hit]
    pub fn update_underwater_drag(&mut self) {
        let under = self.flags & FLAG_UNDERWATER == FLAG_UNDERWATER;
        if let Some(rb) = self.rb.as_mut() {
            rb.drag = if under { 7.0 } else { 0.1 };
        }
    }

    /// port: DroppedItem.CheckUnderwaterStatus — `in_water` = `WaterLevel.Test(position)`;
    /// returns whether the splash effect plays. TODO(exact): the flow impulse (Random draws).
    #[crate::probe::hit]
    pub fn check_underwater_status(&mut self, can_splash: bool, in_water: bool, splash_valid: bool) -> bool {
        if self.rb.is_some_and(|b| b.sleeping) {
            return false;
        }
        let splash = can_splash && in_water && self.flags & FLAG_UNDERWATER == 0 && splash_valid;
        let old = self.flags;
        self.set_flag(FLAG_UNDERWATER, in_water);
        self.on_flags_changed(old, self.flags);
        splash
    }

    fn set_flag(&mut self, f: i32, on: bool) {
        if on {
            self.flags |= f;
        } else {
            self.flags &= !f;
        }
    }

    /// `DroppedItem.OnFlagsChanged`'s stuck and underwater edges.
    pub fn on_flags_changed(&mut self, old: i32, next: i32) {
        let stuck = |f: i32| f & FLAG_STUCK == FLAG_STUCK;
        if !stuck(old) && stuck(next) {
            self.become_inactive(false);
        } else if stuck(old) && !stuck(next) {
            self.become_active(None, false);
        }
        if (old & FLAG_UNDERWATER == FLAG_UNDERWATER) != (next & FLAG_UNDERWATER == FLAG_UNDERWATER) {
            self.update_underwater_drag();
        }
    }

    /// port: DroppedItem.BecomeActive — `parent_body` = the parent's rigidbody velocities;
    /// `in_water` for the CheckUnderwaterStatus it ends with. TODO(exact): re-adding a removed
    /// rigidbody (`remove_rb_on_sleep`) needs SetupRigidbody's graph inputs.
    #[crate::probe::hit]
    pub fn become_active(&mut self, parent_body: Option<([f32; 3], [f32; 3])>, in_water: bool) {
        let rb = self.rb.get_or_insert_with(Body::default);
        rb.kinematic = false;
        rb.collision = self.original_collision_mode;
        rb.sleeping = false;
        if let Some((v, w)) = parent_body {
            rb.velocity = v;
            rb.angular_velocity = w;
        }
        self.has_last_pos = false;
        self.check_underwater_status(false, in_water, false);
        self.update_underwater_drag();
        if let Some(c) = self.child_collider.as_mut() {
            c.layer = self.original_layer;
        }
    }

    /// port: DroppedItem.BecomeInactive — kinematic and discrete (or the body removed with
    /// `remove_rb_on_sleep`), the collider on layer 19.
    #[crate::probe::hit]
    pub fn become_inactive(&mut self, remove_rb_on_sleep: bool) {
        if remove_rb_on_sleep {
            self.rb = None;
        } else if let Some(rb) = self.rb.as_mut() {
            rb.collision = CollisionMode::Discrete;
            rb.kinematic = true;
        }
        if let Some(c) = self.child_collider.as_mut() {
            c.layer = 19;
        }
    }

    /// port: DroppedItem.OnPhysicsNeighbourChanged
    #[crate::probe::hit]
    pub fn on_physics_neighbour_changed(&mut self, in_water: bool) {
        if !self.stuck_in_something() {
            self.become_active(None, in_water);
        }
    }

    /// port: DroppedItem.OnParentChanging — TODO(exact): needs BaseEntity.OnParentChanging; the
    /// SleepCheck invoke (`InvokeRandomized(5.5, 11, Random.Range(-1.1, 1.1))`) is not queued.
    #[crate::probe::hit]
    pub fn on_parent_changing(&mut self, old: u64, new: u64) {
        self.had_parent = false;
        if new != 0 && new != old {
            if self.child_collider.is_some() && !self.stuck_in_something() {
                self.has_last_pos = false;
            }
        } else if new == 0 && old != 0 {
            self.has_last_pos = false;
        }
    }

    /// port: DroppedItem.OnPositionalNetworkUpdate — TODO(exact): needs
    /// BaseEntity.OnPositionalNetworkUpdate first.
    #[crate::probe::hit]
    pub fn on_positional_network_update(&mut self, check: impl FnOnce(&mut Self)) {
        if self.flags & FLAG_HOPPER_ANIMATING == 0 {
            check(self);
        }
    }
}
