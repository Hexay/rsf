//! Ports whose work is on the host's entities and inventories: child lookups, spawned children,
//! inventory creation, the industrial colliders. The graph state they touch is the caller's.

use crate::env::Env;
use crate::graph::Io;
use crate::host::Inventory;
use crate::trace::traced;

/// port: ContainerIOEntity.HasAttachedStorageAdaptor — `cached`: `cachedAdaptor` (net id).
pub fn has_attached_storage_adaptor(env: &mut dyn Env, id: u64, cached: &mut Option<u64>) -> Option<u64> {
    // `cachedAdaptor != null` is Unity's: a destroyed adaptor reads as null
    if let Some(a) = cached.filter(|&a| env.is_valid(a)) {
        return Some(a);
    }
    let found = env.children(id).into_iter().find(|&c| env.is_a(c, "IndustrialStorageAdaptor"));
    if found.is_some() {
        *cached = found;
    }
    found
}

/// port: IOEntity.ClearIndustrialPreventBuilding — every `spawnedColliders` object retired.
pub fn clear_industrial_prevent_building(env: &mut dyn Env, id: u64) {
    env.retire_spawned_colliders(id);
}

/// port: IOEntity.RefreshIndustrialPreventBuilding — the old colliders retired, then one per
/// segment of every industrial output's line (world space; `ioentitypreventbuilding.prefab`).
pub fn refresh_industrial_prevent_building(io: &Io, env: &mut dyn Env, id: u64) {
    clear_industrial_prevent_building(env, id);
    for (i, s) in io.n(id).outputs.iter().enumerate() {
        if s.ty != crate::graph::IoType::Industrial {
            continue;
        }
        let pts = env.output_line_points_world(id, i);
        for w in pts.windows(2) {
            env.spawn_prevent_building(id, i, w[0], w[1]);
        }
    }
}

/// port: ContainerIOEntity.CreateInventory — `onItemAddedRemoved = OnItemAddedOrRemoved`,
/// `onDirty += OnInventoryDirty`; `only_allowed_item`: `SetOnlyAllowedItem(onlyAllowedItem)`.
pub fn container_create_inventory(env: &mut dyn Env, id: u64, give_uid: bool, allowed_contents: i32, max_stack_size: i32, num_slots: i32, only_allowed_item: bool) {
    let inv = Inventory {
        slots: num_slots,
        give_uid,
        allowed_contents: if allowed_contents == 0 { CONTENTS_GENERIC } else { allowed_contents },
        only_allowed_items: only_allowed_item,
        max_stack_size: Some(max_stack_size),
        on_item_added_removed: Some("ContainerIOEntity.OnItemAddedOrRemoved"),
        can_accept_item: None,
    };
    env.create_inventory(id, inv);
    env.add_on_dirty(id, "ContainerIOEntity.OnInventoryDirty");
}

/// port: ContainerIOEntity.OnInventoryDirty — an attached adaptor re-sorts; the network cache goes.
pub fn container_on_inventory_dirty(env: &mut dyn Env, id: u64, cached_adaptor: &mut Option<u64>) {
    if let Some(a) = has_attached_storage_adaptor(env, id, cached_adaptor) {
        env.adaptor_request_sort(a);
    }
    env.invalidate_network_cache(id);
}

/// port: LiquidContainer.OnInventoryDirty — ContainerIOEntity's, then `RefreshWaterLevel` (host).
pub fn liquid_on_inventory_dirty(env: &mut dyn Env, id: u64, cached_adaptor: &mut Option<u64>) {
    container_on_inventory_dirty(env, id, cached_adaptor);
    env.refresh_water_level(id);
}

/// port: IndustrialCrafter.CreateInventory — 13 slots, `canAcceptItem = CanAcceptItem`.
pub fn crafter_create_inventory(env: &mut dyn Env, id: u64, give_uid: bool) {
    let inv = Inventory { slots: 13, give_uid, can_accept_item: Some("IndustrialCrafter.CanAcceptItem"), ..Default::default() };
    env.create_inventory(id, inv);
}

/// `ItemContainer.ContentsType.Generic`.
pub const CONTENTS_GENERIC: i32 = 1;

/// port: ItemBasedFlowRestrictor.CreateInventory — `allowed_contents` 0 means Generic; the valid
/// passthrough items only; `onItemAddedRemoved = OnItemAddedOrRemoved`.
pub fn restrictor_create_inventory(env: &mut dyn Env, id: u64, give_uid: bool, allowed_contents: i32, max_stack_size: i32, num_slots: i32) {
    let inv = Inventory {
        slots: num_slots,
        give_uid,
        allowed_contents: if allowed_contents == 0 { CONTENTS_GENERIC } else { allowed_contents },
        only_allowed_items: true,
        max_stack_size: Some(max_stack_size),
        on_item_added_removed: Some("ItemBasedFlowRestrictor.OnItemAddedOrRemoved"),
        can_accept_item: None,
    };
    env.create_inventory(id, inv);
}

/// port: WaterPurifier.SpawnStorageEnt — a load first looks for a LiquidContainer sibling under
/// the parent; none (and no storage yet) → the `storagePrefab` at its anchor under the parent.
/// Then `SetConnectedTo(this)`.
pub fn purifier_spawn_storage_ent(io: &mut Io, env: &mut dyn Env, id: u64, load: bool) {
    traced(io, "WaterPurifier.SpawnStorageEnt", Some(id), Vec::new, |io| {
        let mut storage = match &io.n(id).kind {
            crate::kind::Kind::Liquid(l) => l.purifier.as_ref().and_then(|p| p.storage),
            _ => None,
        };
        if load
            && let Some(parent) = env.parent(id)
            && let Some(c) = env.children(parent).into_iter().find(|&c| c != id && env.is_a(c, "LiquidContainer"))
        {
            storage = Some(c);
        }
        let storage = match storage {
            Some(s) => s,
            None => {
                let parent = env.parent(id);
                env.spawn_prefab(id, "storagePrefab", "storagePrefabAnchor", parent)
            }
        };
        crate::purifier::link_storage(io, id, storage);
    })
}

/// `IOEntity.IORef`: `entityRef` (a net id) and its cached `ioEnt`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IoRef {
    pub entity_ref: Option<u64>,
    pub io_ent: Option<u64>,
}

/// port: IOEntity.IORef.Init — a cached entity with no valid ref sets the ref; a valid ref
/// re-reads the entity's IOEntity (`None` when it has none).
pub fn io_ref_init(env: &mut dyn Env, r: &mut IoRef) {
    if let Some(e) = r.io_ent
        && !r.entity_ref.is_some_and(|x| env.is_valid(x))
    {
        r.entity_ref = Some(e);
    }
    if let Some(x) = r.entity_ref.filter(|&x| env.is_valid(x)) {
        r.io_ent = env.is_a(x, "IOEntity").then_some(x);
    }
}

/// port: ElevatorLift.SetOwnerElevator — `ownerElevator.Set(e)`.
/// port: PhoneController.set_currentPlayer — `currentPlayerRef.Set(value)`.
pub fn set_entity_ref(r: &mut Option<u64>, value: Option<u64>) {
    *r = value;
}

/// port: BiofuelGenerator.SpawnStirMount — `stirMountPrefab` at `stirMountPoint`, parented here.
pub fn biofuel_spawn_stir_mount(env: &mut dyn Env, id: u64) -> u64 {
    env.spawn_prefab(id, "stirMountPrefab", "stirMountPoint", Some(id))
}
