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

    /// Output `slot`'s `linePoints` through `transform.localToWorldMatrix` (`MultiplyPoint3x4`).
    fn output_line_points_world(&mut self, _id: u64, _slot: usize) -> Vec<[f32; 3]> {
        Vec::new()
    }

    /// One RefreshIndustrialPreventBuilding segment `from` → `to`: the prefab at
    /// `Lerp(to, from, 0.5)` facing `to - from`, parented, its capsule `height = distance + radius`
    /// (kept in `spawnedColliders`), its ColliderInfo_Pipe pointing at `slot`.
    fn spawn_prevent_building(&mut self, _id: u64, _slot: usize, _from: [f32; 3], _to: [f32; 3]) {}

    /// `inventory.onDirty += <method>`.
    fn add_on_dirty(&mut self, _id: u64, _method: &'static str) {}

    /// `IndustrialStorageAdaptor.RequestSort()`.
    fn adaptor_request_sort(&mut self, _adaptor: u64) {}

    /// `BaseNetworkable.InvalidateNetworkCache()`.
    fn invalidate_network_cache(&mut self, _id: u64) {}

    /// `LiquidContainer.RefreshWaterLevel()`.
    fn refresh_water_level(&mut self, _id: u64) {}

    /// `inventory.Load(info.msg.storageBox.contents)`, `capacity = numSlots`.
    fn inventory_load(&mut self, _id: u64) {}

    /// The class's own `CreateInventory(giveUID: true)` + `OnInventoryFirstCreated(inventory)`.
    fn create_default_inventory(&mut self, _id: u64) {}

    /// `ItemBasedFlowRestrictor.RefreshCurrentPassthroughItemId()`.
    fn refresh_current_passthrough_item_id(&mut self, _id: u64) {}

    /// `cachedPuzzleReset.Load(info)`.
    fn puzzle_reset_load(&mut self, _id: u64) {}

    /// `FileSystem.Load<PowergridStageConfig>(…)`: each stage's `requiredFuses`.
    fn powergrid_stage_config(&mut self) -> Option<Vec<i32>> {
        None
    }

    /// `PowergridManager.Server_AddPowergridEntity(this)`.
    fn powergrid_add_entity(&mut self, _id: u64) {}

    /// Telephone.Load's `Controller` fields from `info.msg.telephone` (the using player only off disk).
    fn phone_load(&mut self, _id: u64, _from_disk: bool) {}

    /// `Controller.ServerHangUp()`.
    fn phone_hang_up(&mut self, _id: u64) {}

    /// `Controller.OnFlagsChanged(old, next)`.
    fn phone_controller_on_flags_changed(&mut self, _id: u64, _old: i32, _next: i32) {}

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
    /// `BoxController.Load(info)`.
    Load,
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
