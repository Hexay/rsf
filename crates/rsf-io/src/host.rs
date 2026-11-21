//! The vanilla callees outside the IO graph that rsf-io's ports call: inventories, child entities,
//! TOD listeners, grids, the phone and camera hosts. [`crate::env::Env`]'s supertrait; every
//! method defaults to "no engine" (nothing happens, nothing found), so an implementor overrides
//! only what its world holds.

use crate::life::PhoneLife;

pub trait Host {
    /// `Elevator.UpdateChildEntities(isTop)`.
    fn elevator_update_child_entities(&mut self, _id: u64, _is_top: bool) {}

    /// `FarmLightGrid.Add(light, x, z)`.
    fn farm_light_grid_add(&mut self, _id: u64, _x: f32, _z: f32) {}

    /// `TOD_Sky.Instance.Components.Time.OnMinute += DigitalClock.OnMinute`.
    fn subscribe_on_minute(&mut self, _id: u64) {}

    /// A Telephone's `Controller.ServerInit()` / `Controller.PostServerLoad()`.
    fn phone_controller(&mut self, _id: u64, _call: PhoneLife) {}

    /// `inventory.canAcceptItem += <method>` (Delegate.Combine).
    fn add_can_accept_item(&mut self, _id: u64, _method: &'static str) {}

    /// `inventory.canAcceptItem = <method>`.
    fn set_can_accept_item(&mut self, _id: u64, _method: &'static str) {}

    /// StorageMonitor: `onItemAddedRemoved`, `onItemAddedToStack`, `onItemRemovedFromStack` +=.
    fn storage_monitor_subscribe(&mut self, _id: u64) {}

    /// IndustrialStorageAdaptor: `_cachedParent = null; cachedContainer = null`.
    fn adaptor_clear_cache(&mut self, _id: u64) {}

    /// `CCTV_RC.UpdateRotation(delta)`.
    fn cctv_update_rotation(&mut self, _id: u64, _delta: f32) {}

    /// `CCTV_RC.WorkQueue.Remove(this)`.
    fn cctv_work_queue_remove(&mut self, _id: u64) {}

    /// `BaseEntity.GetBuildingPrivilege()`: the cupboard's net id.
    fn building_privilege(&mut self, _id: u64) -> Option<u64> {
        None
    }

    /// `GetBuildingPrivilege(WorldSpaceBounds(), cached, cacheDuration, null, ignorePosition)`.
    fn building_privilege_in_bounds(&mut self, _id: u64, _cached: bool, _cache_duration: f32, _ignore_position: bool) -> Option<u64> {
        None
    }

    /// `FileStorage.server`'s `DELETE … WHERE crc, filetype, entid` and `_cache.Remove(crc)`.
    fn file_storage_remove(&mut self, _crc: u32, _ty: i32, _entity: u64) {}

    /// `EntityRef.IsValid(serverside: true)`: the entity exists and is not destroyed.
    fn is_valid(&mut self, _id: u64) -> bool {
        false
    }

    /// `ItemMod.Passes(item)` of the item's mod `module` (its class name).
    fn item_mod_passes(&mut self, _module: &str, _item: u64) -> bool {
        true
    }

    /// `BaseEntity.children` (net ids, in order).
    fn children(&mut self, _id: u64) -> Vec<u64> {
        Vec::new()
    }

    /// `GetParentEntity()`.
    fn parent(&mut self, _id: u64) -> Option<u64> {
        None
    }

    /// `entity is <class>` (the class or a subclass).
    fn is_a(&mut self, _id: u64, _class: &str) -> bool {
        false
    }

    /// `GameManager.server.CreateEntity(<prefab field>.resourcePath, <anchor>.localPosition,
    /// <anchor>.localRotation)`, `SetParent(parent)`, `Spawn()`: the new entity's net id.
    fn spawn_prefab(&mut self, _id: u64, _prefab_field: &str, _anchor: &str, _parent: Option<u64>) -> u64 {
        0
    }

    /// `spawnedColliders`: each `gameManager.Retire(collider.gameObject)`, then the list cleared.
    fn retire_spawned_colliders(&mut self, _id: u64) {}

    /// `Pool.Get<ItemContainer>()`, `entityOwner = this`, set up as `inv`, `ServerInitialize(null,
    /// slots)`, `GiveUID()` when asked.
    fn create_inventory(&mut self, _id: u64, _inv: Inventory) {}

    /// `WaterLevel.GetWaterInfo(pos, waves: false, volumes: true, entity).isValid`.
    fn water_info_valid(&mut self, _id: u64, _pos: [f32; 3]) -> bool {
        false
    }

    /// `TerrainMeta.TopologyMap.GetTopology(pos)`.
    fn topology(&mut self, _pos: [f32; 3]) -> i32 {
        0
    }

    /// A DeployableBoomBox's `BoxController` (the host's BoomBox) call.
    fn boombox_controller(&mut self, _id: u64, _call: BoomBoxCall) {}

    /// `WaterLevel.GetWaterFlowDirection(<anchor>.position)` at entity `id`'s `anchor` transform.
    fn water_flow_direction(&mut self, _id: u64, _anchor: &str) -> [f32; 3] {
        [0.0; 3]
    }
}

/// What a DeployableBoomBox forwards to its `BoxController`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoomBoxCall {
    /// `BoxController.Save(info)`.
    Save,
}

/// An `ItemContainer` as a port creates it (fields left at the container's defaults otherwise).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Inventory {
    pub slots: i32,
    pub give_uid: bool,
    /// `allowedContents` (0: the container's default).
    pub allowed_contents: i32,
    /// `SetOnlyAllowedItems(<the class's valid items>)`.
    pub only_allowed_items: bool,
    pub max_stack_size: Option<i32>,
    /// `canAcceptItem = <method>`.
    pub can_accept_item: Option<&'static str>,
    /// `onItemAddedRemoved = <method>`.
    pub on_item_added_removed: Option<&'static str>,
}
