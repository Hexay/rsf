//! Doors: `Door` (and every subclass that keeps its open state machine: gates, garage and hatch
//! doors, bar doors, apartment doors), `DoorCloser`'s auto-close, slots, NPC interaction and what
//! `Save` writes. The animator is the engine's: the port decides when `Busy` starts, the server
//! clears it at the clip's end (docs/server/BASE.md § Doors).

pub mod bounds;
mod closer;
pub mod colliders;
pub mod lifecycle;
pub mod navgate;
pub mod navgate_init;
#[cfg(test)]
mod navgate_tests;
pub mod npc_trigger;
mod open;
pub mod push;
mod save;
mod slots;

pub use closer::{send_close, think};
pub use open::{close_request, force_open_npc_door, on_flags_changed, set_locked, set_open, update_animation_parameters};
pub use save::{ApartmentSave, DoorSave, load, save};
pub use slots::{get_player_lock_permission, has_slot, initialize_npc_interaction, is_npc_openable};

use crate::env::Env;

/// `BaseEntity.Flags` the doors read.
pub mod flags {
    pub const OPEN: i32 = 0x8;
    pub const LOCKED: i32 = 0x10;
    pub const BUSY: i32 = 0x2000;
}

/// `BaseEntity.Slot`.
pub mod slot {
    pub const LOCK: i32 = 0;
    pub const UPPER_MODIFIER: i32 = 2;
    pub const CENTER_DECORATION: i32 = 5;
    pub const LOWER_CENTER_DECORATION: i32 = 6;
}

/// A door prefab's serialized fields.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DoorDef {
    pub can_npc_open: bool,
    pub can_hand_open: bool,
    pub is_security_door: bool,
    pub can_take_lock: bool,
    pub can_take_closer: bool,
    pub can_take_knocker: bool,
    pub check_phys_boxes_on_open: bool,
    /// `HasVehiclePushBoxes`: `vehiclePhysBoxes` is not empty.
    pub vehicle_push_boxes: bool,
    pub open_anim_length: f32,
    pub close_anim_length: f32,
}

impl Default for DoorDef {
    fn default() -> Self {
        Self {
            can_npc_open: true,
            can_hand_open: true,
            is_security_door: false,
            can_take_lock: true,
            can_take_closer: false,
            can_take_knocker: false,
            check_phys_boxes_on_open: false,
            vehicle_push_boxes: false,
            open_anim_length: 4.0,
            close_anim_length: 4.0,
        }
    }
}

/// A door's server state.
#[derive(Debug, Clone, PartialEq)]
pub struct Door {
    pub id: u64,
    pub def: DoorDef,
    pub flags: i32,
    /// `canNpcOpen` (`InitializeNpcInteraction` clears it on a lockable door).
    pub can_npc_open: bool,
    /// `AnimatedBuildingBlock.animatorIsOpen`
    pub anim_open: bool,
    /// `AnimatedBuildingBlock.animatorNeedsInitializing`
    pub anim_needs_init: bool,
    /// `ApartmentDoor` `(RoomNumber, ApartmentId)`.
    pub apartment: Option<ApartmentSave>,
}

impl Door {
    pub fn new(id: u64, def: DoorDef) -> Self {
        Self { id, def, flags: 0, can_npc_open: def.can_npc_open, anim_open: true, anim_needs_init: true, apartment: None }
    }

    pub fn has(&self, flag: i32) -> bool {
        self.flags & flag != 0
    }
}

/// A door closer: its parent, whether it has children of its own, `delay`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Closer {
    pub id: u64,
    pub has_children: bool,
    pub delay: f32,
}

/// What the door ports ask the engine besides [`Env`].
pub trait DoorEnv: Env {
    /// `BaseEntity.SetFlag(flag, on, networkupdate)` on `d`: on a change, `d.flags` and
    /// `OnFlagsChanged` (the engine's dispatch to [`on_flags_changed`]).
    fn set_flag(&mut self, d: &mut Door, flag: i32, on: bool, network: bool);
    /// `Invoke(method, delay)` on entity `ent` (a pending one is replaced).
    fn invoke(&mut self, ent: u64, method: &'static str, delay: f32);
    fn send_network_update_immediate(&mut self, _ent: u64) {}
    /// `GetSlot(Slot.UpperModifier)` when it is a `DoorCloser`.
    fn closer(&mut self, d: &Door) -> Option<Closer>;
    /// `GetSlot(Slot.Lock) as BaseLock`: its net id.
    fn lock(&mut self, d: &Door) -> Option<u64>;
    /// `BaseLock.GetPlayerLockPermission(player)`.
    fn lock_permission(&mut self, lock: u64, player: u64) -> bool;
    /// `CancelInvoke(method)` on entity `ent`.
    fn cancel_invoke(&mut self, _ent: u64, _method: &'static str) {}
    /// `ToggleVehiclePushBoxes(state)`: the boxes' `gameObject.SetActive`.
    fn toggle_vehicle_push_boxes(&mut self, _d: &Door, _on: bool) {}
    /// `ReverseDoorAnimation(wasOpening, reverse)`: the animator plays the other clip from
    /// `1 - normalizedTime`.
    fn reverse_door_animation(&mut self, _d: &Door, _was_opening: bool, _reverse: bool) {}
    /// `ClientRPC(RpcTarget.NetworkGroup(name), args…)`.
    fn client_rpc_bools(&mut self, _ent: u64, _name: &'static str, _args: &[bool]) {}
}
