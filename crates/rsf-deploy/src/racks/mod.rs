//! Racks: `WeaponRack` (its slot grid, mounting and taking weapons, ammo, Save/Load),
//! `Mannequin` (clothing swap, poses, item filter, Save) and `HitchTrough` (hitch refs in Save).
//! Item moves, held entities and magazines are the engine's ([`RackEnv`], [`MannequinEnv`]);
//! docs/server/DEPLOYABLES.md § Racks.

pub mod defs;
mod grid;
pub mod held;
mod hitch;
mod mannequin;
mod rack;
pub mod spawn;

pub use grid::SavedSlot;
pub use hitch::{Hitch, load_hitch, save_hitch};
pub use mannequin::{
    ClothingSave, IS_EQUIPPING, Mannequin, MannequinEnv, To, change_pose, clear_equipping, item_filter, request_swap,
    save_mannequin, swap_player_inventory_with_container,
};
pub use rack::{
    Ammo, RackEnv, RackItem, give_player_all_weapons, give_player_weapon, inventory_item_filter, load_weapon_ammo,
    mount_back_slot, mount_held, mount_weapon, on_item_added_or_removed, swap_player_weapon, unload_weapon,
};

/// `WeaponRack.RackType`.
pub const BOARD: i32 = 0;
pub const STAND: i32 = 1;

/// A weapon rack prefab's serialized fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RackDef {
    /// `Type` ([`BOARD`] / [`STAND`]).
    pub kind: i32,
    pub capacity: i32,
    pub grid_x: i32,
    pub grid_y: i32,
    /// `CustomRackType` (`SpecialRackType`; 0 = None).
    pub custom: i32,
}

/// `WorldModelRackMountConfig` of an item's world model (out/truth racks.json `mount`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MountConfig {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub excluded: Vec<i32>,
    pub can_reload: bool,
    /// `CustomPositions`' rack types.
    pub custom: Vec<i32>,
}

/// The player container an item moves to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Where {
    Wear,
    Belt,
    Main,
}

/// `WeaponRackSlot`; item definitions as item ids (0 = null).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Slot {
    pub used: bool,
    pub item_def: i32,
    pub client_item_id: i32,
    pub client_skin: u64,
    pub ammo_def: i32,
    pub ammo_item_id: i32,
    pub ammo_count: i32,
    pub ammo_max: i32,
    pub condition: f32,
    pub inventory_index: i32,
    pub grid_slot_index: i32,
    pub rotation: i32,
    pub reload_time: f32,
    pub ammo_types: i32,
}

/// A weapon rack: `gridSlots` (one per inventory position) and `gridCellSlotReferences` (the
/// slot covering each grid cell, by its index in `slots`).
#[derive(Debug, Clone, PartialEq)]
pub struct Rack {
    pub id: u64,
    pub def: RackDef,
    pub slots: Vec<Slot>,
    pub cells: Vec<Option<usize>>,
}

impl Rack {
    /// port: WeaponRack.InitShared — `Capacity` empty slots, `ClearGridCellContentsRefs` (a null
    /// grid: allocated empty).
    pub fn new(id: u64, def: RackDef) -> Self {
        let slots = vec![Slot::default(); def.capacity.max(0) as usize];
        let cells = vec![None; (def.grid_x * def.grid_y).max(0) as usize];
        Self { id, def, slots, cells }
    }
}
