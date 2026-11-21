//! Breadth-pass ports of `Item`, `ItemContainer` and the item mods over vanilla's object graph: an
//! arena of items and containers with vanilla's parent pointers, so pointer-chasing methods port
//! line for line. Unwired: the exact pass maps `item::Item`/`ItemContainer` and the ECS onto it.
//! Entity-side effects are queued in [`ItemGraph::effects`], never applied here.

pub mod accessors;
pub mod container_flags;
pub mod container_owner;
pub mod container_slots;
pub mod container_stacks;
pub mod def;
pub mod delegates;
pub mod effects;
pub mod entity;
pub mod item_condition;
pub mod item_flags;
pub mod item_life;
pub mod item_move;
pub mod item_parent;
pub mod item_tree;
pub mod manager;
pub mod mods;

pub use effects::Effect;
pub use entity::{EntityKind, GEntity, PlayerState};
use rsf_proto::generated::protobuf::ItemInstanceData;
use rustc_hash::FxHashMap;

/// `Mathf.Clamp(float)`: never panics (min > max yields max).
pub fn mathf_clamp(v: f32, min: f32, max: f32) -> f32 {
    if v < min {
        min
    } else if v > max {
        max
    } else {
        v
    }
}

/// An item slot in the arena (not its `uid`, which `DoRemove` zeroes).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ItemRef(pub u32);

/// A container slot in the arena.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ContainerRef(pub u32);

/// `Item`'s fields the ported methods read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GItem {
    /// `info.itemid`; the definition is `ItemGraph::defs[itemid]`.
    pub itemid: i32,
    pub uid: u64,
    pub dirty: bool,
    pub amount: i32,
    pub position: i32,
    pub remove_time: f32,
    pub fuel: f32,
    pub is_server: bool,
    pub instance_data: Option<Box<ItemInstanceData>>,
    pub skin: u64,
    pub icon_image_id: u32,
    pub name: Option<String>,
    pub text: Option<String>,
    pub cook_time_left: f32,
    pub radioactivity: f32,
    pub ownership: Option<Vec<super::Ownership>>,
    /// `Item.Flag` bits.
    pub flags: i32,
    pub contents: Option<ContainerRef>,
    pub parent: Option<ContainerRef>,
    /// `worldEnt.uid` (0: none).
    pub world_ent: u64,
    /// `heldEntity.uid` (0: none).
    pub held_entity: u64,
    pub condition: f32,
    pub max_condition: f32,
    /// `onCycle` subscribers, in subscription order.
    pub on_cycle: Vec<CycleHandler>,
    /// `OnDirty` subscriber count (the handlers live with their owners).
    pub on_dirty: u32,
}

/// An `Item.onCycle` delegate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CycleHandler {
    /// `ItemModCookable.CycleCooking`.
    Cooking,
    /// `ItemModCycle.OnItemCreated`'s closure: the mod's index in `mods` and its captured
    /// `timeTaken`.
    Cycle { mod_index: usize, time_taken: f32 },
}

/// `ItemContainer`'s fields the ported methods read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GContainer {
    pub uid: u64,
    /// `ItemContainer.Flag` bits.
    pub flags: i32,
    pub allowed_contents: i32,
    /// `onlyAllowedItems` itemids; `None` = null.
    pub only_allowed_items: Option<Vec<i32>>,
    /// `blockedItems` itemids; `None` = null.
    pub blocked_items: Option<Vec<i32>>,
    /// `availableSlots` (`ItemSlot` bits).
    pub available_slots: Vec<i32>,
    pub capacity: i32,
    pub dirty: bool,
    pub item_list: Vec<ItemRef>,
    pub temperature: f32,
    pub parent: Option<ItemRef>,
    /// `playerOwner` net id (0: none).
    pub player_owner: u64,
    /// `entityOwner` net id (0: none).
    pub entity_owner: u64,
    pub is_server: bool,
    pub max_stack_size: i32,
    pub allow_items_to_increase_to_max_stack_size: bool,
    pub container_volume: i32,
    /// `itemsWithOnCycle`, in insertion order; `None` = null (pooled away).
    pub items_with_on_cycle: Option<Vec<ItemRef>>,
    /// Every delegate subscription, in `Delegate.Combine` order (see `delegates`).
    pub subs: Vec<delegates::Sub>,
}

/// `ItemDefinition.condition`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ConditionDef {
    pub enabled: bool,
    pub max: f32,
    pub repairable: bool,
    pub maintain_max_condition: bool,
}

/// `ItemDefinition`'s fields the ported methods read.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GDef {
    pub itemid: i32,
    pub shortname: String,
    pub stackable: i32,
    /// `ItemDefinition.Flag` bits.
    pub flags: u32,
    pub condition: ConditionDef,
    /// `occupySlots` (`ItemSlot` bits).
    pub occupy_slots: i32,
    pub volume: i32,
    pub base_radioactivity: f32,
    pub quick_despawn: bool,
    /// `despawnMultiplier`'s rarity input, redirect already applied (`Item.despawnMultiplier`).
    pub despawn_multiplier: i32,
    /// `isRedirectOf`'s itemid.
    pub redirect_of: Option<i32>,
    /// `itemMods`, in component order. TODO(exact): build from truth items.json `components`.
    pub mods: Vec<mods::ModEntry>,
    /// `ItemModArmorInsert` present: `(SpeedReduction, protectionProperties.amounts)`.
    pub armor_insert: Option<(f32, Option<Vec<f32>>)>,
    /// `ItemModCompostable.BaitValue` when the component exists.
    pub compost_bait_value: Option<f32>,
    /// `ItemModWearable` present.
    pub wearable: bool,
    pub supports_stackable_ownership: bool,
    /// `ItemBlueprint` component present (`ItemDefinition.Blueprint`).
    pub has_blueprint: bool,
    /// `worldModelOverrides` as `(minStackSize, worldModel prefab id)`, in array order.
    pub world_models: Vec<(i32, u32)>,
    /// `worldModelPrefab` id (0: invalid).
    pub world_model: u32,
    /// The world model's `WorldModel.mass` (0: none).
    pub world_model_mass: f32,
    /// `itemType` (`ItemContainer.ContentsType`).
    pub item_type: i32,
    /// `amountType == AmountType.Genetics`.
    pub genetics: bool,
    /// `Blueprint.GetWorkbenchLevel()` (0: no blueprint).
    pub workbench_level: i32,
    /// An `ItemModSign` component.
    pub sign: bool,
    /// An `ItemModConditionRefrigeratedTime` in children.
    pub refrigerated_time_mod: bool,
    /// The `ItemModProjectile` component (not an ItemMod).
    pub projectile: Option<ProjectileDef>,
    /// `_skins2`, the workshop skin cache (`None`: not built).
    pub skins2: Option<Vec<u64>>,
    /// `ItemCategory` (Weapon = 0).
    pub category: i32,
    /// `Rust.Era`.
    pub era: i32,
    /// `Rust.EraRestriction` bits.
    pub era_restrictions: i32,
}

/// `ItemModProjectile`'s fields.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectileDef {
    /// `ammoType` (`Rust.AmmoTypes` bits).
    pub ammo_type: i32,
    /// `projectileObject` prefab id.
    pub projectile_object: u32,
    /// `SkinOverrides` as `(SkinnedWeapon prefab id, OverrideProjectile prefab id)`.
    pub skin_overrides: Vec<(u32, u32)>,
}

/// Vanilla's item object graph.
#[derive(Debug, Default)]
pub struct ItemGraph {
    pub items: Vec<Option<GItem>>,
    pub containers: Vec<Option<GContainer>>,
    pub defs: FxHashMap<i32, GDef>,
    /// Server entities by net id.
    pub entities: FxHashMap<u64, GEntity>,
    /// Engine side effects in call order (held entity flags, kills, ItemManager queues …).
    pub effects: Vec<Effect>,
    /// `UnityEngine.Time.time` for `Remove`.
    pub time: f32,
    /// `ItemModFoodSpoiling.foodSpoilItems` (static), in insertion order.
    pub food_spoil_items: Vec<ItemRef>,
    /// `Net.sv.TakeUID()`'s next values (container uids, spawned entities' net ids), in order;
    /// for an entity, empty = CreateEntity returned null. TODO(exact): the engine's counter.
    pub uids: std::collections::VecDeque<u64>,
    /// `UnityEngine.Random` float draws (Range(a, b) already mapped), in call order; empty = 0.
    /// TODO(exact): the per-site streams of `crate::rand`.
    pub random: std::collections::VecDeque<f32>,
    /// `UnityEngine.Random.Range(int, int)` draws, in call order; empty = the minimum.
    pub random_ints: std::collections::VecDeque<i32>,
    /// `FishLookup.BaitItems` itemids.
    pub bait_items: Vec<i32>,
    /// `Inventory.stackable_item_ownership`.
    pub stackable_item_ownership: bool,
    /// `Server.maxFoodSpoilTimeDiffForItemStack`, `Server.normalisedFoodSpoilTimeStackThreshold`.
    pub food_stack_convars: (f32, f32),
    /// `ConVar.Server.composterUpdateInterval`.
    pub composter_update_interval: f32,
    /// `Rust.Application.isLoadingSave`.
    pub loading_save: bool,
}

impl ItemGraph {
    pub fn item(&self, r: ItemRef) -> &GItem {
        match self.items[r.0 as usize].as_ref() {
            Some(x) => x,
            None => panic!("dead item {r:?}"),
        }
    }

    pub fn item_mut(&mut self, r: ItemRef) -> &mut GItem {
        match self.items[r.0 as usize].as_mut() {
            Some(x) => x,
            None => panic!("dead item {r:?}"),
        }
    }

    pub fn container(&self, r: ContainerRef) -> &GContainer {
        match self.containers[r.0 as usize].as_ref() {
            Some(x) => x,
            None => panic!("dead container {r:?}"),
        }
    }

    pub fn container_mut(&mut self, r: ContainerRef) -> &mut GContainer {
        match self.containers[r.0 as usize].as_mut() {
            Some(x) => x,
            None => panic!("dead container {r:?}"),
        }
    }

    pub fn def(&self, r: ItemRef) -> &GDef {
        &self.defs[&self.item(r).itemid]
    }

    /// `EntityRef.Get(serverside)`: the id while the entity lives.
    pub fn entity_ref(&self, id: u64) -> Option<u64> {
        (id != 0 && self.entities.contains_key(&id)).then_some(id)
    }

    pub fn entity_kind(&self, id: u64) -> Option<EntityKind> {
        self.entity_ref(id).map(|e| self.entities[&e].kind)
    }

    pub fn add_item(&mut self, item: GItem) -> ItemRef {
        self.items.push(Some(item));
        ItemRef(self.items.len() as u32 - 1)
    }

    pub fn add_container(&mut self, c: GContainer) -> ContainerRef {
        self.containers.push(Some(c));
        ContainerRef(self.containers.len() as u32 - 1)
    }
}
