//! The slice of a live server entity that item code reads.

use super::ContainerRef;

/// The entity classes item code tests with `is`/`as`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EntityKind {
    #[default]
    Other,
    Player,
    HeldEntity,
    WorldItem,
    DroppedItem,
    /// `BaseOven`, with its slot temperature as `GEntity::temperature`.
    Oven,
    CookingWorkbench,
    /// An `IItemContainerEntity` (StorageContainer …), its `inventory`.
    ItemContainerEntity(ContainerRef),
}

/// A live server entity an item references (`EntityRef.Get` finds it).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GEntity {
    pub kind: EntityKind,
    pub enable_saving: bool,
    /// `BaseOven.GetTemperature(slot)`, the same for every slot here. TODO(exact): per-slot.
    pub temperature: f32,
    pub player: Option<PlayerState>,
    /// `transform.position`.
    pub position: [f32; 3],
    /// `IFoodSpoilModifier.GetSpoilMultiplier(item)` (`None`: no such component).
    /// TODO(exact): per item.
    pub spoil_multiplier: Option<f32>,
    /// `IIdealSlotEntity.GetIdealSlot` (`None`: not one). TODO(exact): per player/item.
    pub ideal_slot: Option<i32>,
}

/// What item code reads off a `BasePlayer`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PlayerState {
    pub dead: bool,
    pub sleeping: bool,
    pub head_underwater: bool,
    pub npc: bool,
    /// `AirFactor()`.
    pub air_factor: f32,
    /// `WaterLevel.GetWaterDepth(eyes.position, waves, volumes, player)`.
    pub eyes_water_depth: f32,
    /// `modifiers.GetValue(Crafting_Quality)`.
    pub crafting_quality: f32,
    pub main: Option<ContainerRef>,
    pub wear: Option<ContainerRef>,
}
