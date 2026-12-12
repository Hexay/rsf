//! `BuriedItems` (BuriedItems.cs, BuriedItem.cs): the metal-detector item store, expiry-sorted and
//! in a 128 m `Spatial.Grid`. Breadth pass: unwired; clocks (`DateTimeOffset.UtcNow` ms) and the
//! static `System.Random` draw are parameters.

use std::collections::{BTreeMap, HashMap};

use bevy_ecs::prelude::*;
use rsf_ai::spatial::Grid;
use rsf_proto::generated::protobuf::{BuriedItems as ProtoBuriedItems, BuriedItemsStoredBuriedItem, ItemOwnershipAmount};
use rsf_proto::generated::unityengine::Vector2;

/// `BuriedItems.expiryTime` (s).
pub const EXPIRY_TIME: f32 = 86400.0;
/// `BuriedItems.maxBuriedItems`.
pub const MAX_BURIED_ITEMS: usize = 32;
/// `BuriedItems.buriedItemWeight`.
pub const BURIED_ITEM_WEIGHT: i32 = 100;
/// `BuriedItems.buryItemChance`.
pub const BURY_ITEM_CHANCE: f32 = 0.85;

/// `ItemOwnershipShare`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnershipShare {
    pub amount: i32,
    pub username: Option<String>,
    pub reason: Option<String>,
}

/// `BuriedItem`.
#[derive(Debug, Clone, PartialEq)]
pub struct BuriedItem {
    pub item_id: Option<i32>,
    pub uid: u64,
    pub ownership_share: Option<OwnershipShare>,
    pub skin_id: Option<u64>,
    pub expiry_time: i64,
    pub location: (f32, f32),
    pub condition: Option<f32>,
}

/// The item fields `BuriedItem.Create(Item, …)` reads.
#[derive(Debug, Clone, PartialEq)]
pub struct BuryItem {
    pub uid: u64,
    /// `info.itemid`; None = no `ItemDefinition` (logged, nothing buried).
    pub item_id: Option<i32>,
    pub allow_burying: bool,
    /// `hasCondition ? condition : null`.
    pub condition: Option<f32>,
    pub first_ownership: Option<OwnershipShare>,
    pub skin: u64,
}

/// `BuriedItems.Instance`.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BuriedItemsInstance(pub Option<Entity>);

/// port: BuriedItems.get_Instance
#[crate::probe::hit]
pub fn instance(world: &World) -> Option<Entity> {
    world.get_resource::<BuriedItemsInstance>().and_then(|i| i.0)
}

/// port: BuriedItems.set_Instance
#[crate::probe::hit]
pub fn set_instance(world: &mut World, e: Option<Entity>) {
    world.insert_resource(BuriedItemsInstance(e));
}

/// `BuriedItems`' server fields.
pub struct BuriedItemsState {
    /// `Grid<BuriedItem>(128)`, keyed by uid.
    pub grid: Grid<u64>,
    /// `SortedList<long, BuriedItem>`.
    pub item_expiry_tracking: BTreeMap<i64, BuriedItem>,
    /// `uidItemMapping`: uid → its expiry key.
    pub uid_item_mapping: HashMap<u64, i64>,
    pub last_expiry_time: Option<(i64, i64)>,
}

impl Default for BuriedItemsState {
    fn default() -> Self {
        Self {
            grid: Grid::new(128, 8096.0),
            item_expiry_tracking: BTreeMap::new(),
            uid_item_mapping: HashMap::new(),
            last_expiry_time: None,
        }
    }
}

/// port: BuriedItem.Create(Item,UnityEngine.Vector3,System.Int64)
#[crate::probe::hit]
pub fn create_buried_item(item: &BuryItem, x: f32, z: f32, expiry_time: i64) -> Option<BuriedItem> {
    let Some(item_id) = item.item_id else {
        tracing::error!("Tried to create a buried item with an item that has no ItemDefinition! UID: {}", item.uid);
        return None;
    };
    Some(BuriedItem {
        item_id: Some(item_id),
        uid: item.uid,
        ownership_share: item.first_ownership.clone(),
        skin_id: (item.skin != 0).then_some(item.skin),
        expiry_time,
        location: (x, z),
        condition: item.condition,
    })
}

/// port: BuriedItem.Create(ProtoBuf.BuriedItems/StoredBuriedItem)
#[crate::probe::hit]
pub fn create_from_stored(s: &BuriedItemsStoredBuriedItem, now_ms: i64) -> BuriedItem {
    BuriedItem {
        item_id: Some(s.item_id),
        uid: s.uid,
        ownership_share: s.ownership.as_deref().map(|o| OwnershipShare {
            amount: o.amount,
            username: o.username.clone(),
            reason: o.reason.clone(),
        }),
        skin_id: Some(s.skin_id),
        expiry_time: now_ms + s.expiry_time_diff,
        location: (s.location.x, s.location.y),
        condition: (s.condition >= 0.0).then_some(s.condition),
    }
}

impl BuriedItemsState {
    /// port: BuriedItems.ServerInit — after the base's; then `Instance = this`.
    #[crate::probe::hit]
    pub fn server_init(&mut self, world: &mut World, e: Entity) {
        self.clear();
        set_instance(world, Some(e));
    }

    /// port: BuriedItems.Register — `next_double` = `Random.NextDouble()` (drawn only for a valid,
    /// buriable item); `now_ms` = `DateTimeOffset.UtcNow` in Unix ms.
    #[crate::probe::hit]
    pub fn register(&mut self, item: &BuryItem, x: f32, z: f32, next_double: impl FnOnce() -> f64, now_ms: i64) {
        if item.uid != 0 && item.allow_burying && next_double() <= f64::from(BURY_ITEM_CHANCE) && self.item_expiry_tracking.len() < MAX_BURIED_ITEMS {
            // TODO(exact): TimeSpan.FromSeconds rounds to whole ms (and DateTimeOffset.Add ticks).
            let num = now_ms + (f64::from(EXPIRY_TIME) * 1000.0) as i64; // as-ok: a constant
            if let Some(b) = create_buried_item(item, x, z, num) {
                self.add(b);
            }
        }
    }

    /// port: BuriedItems.Add — `TryAdd` can't fail after `HandleDuplicateExpiryTimes`' bump.
    #[crate::probe::hit]
    pub fn add(&mut self, mut b: BuriedItem) {
        loop {
            self.handle_duplicate_expiry_times(&mut b);
            if self.item_expiry_tracking.contains_key(&b.expiry_time) {
                tracing::error!("Failed to add buried item with expiry time {} to the expiry tracking list, retrying.", b.expiry_time);
                continue;
            }
            self.grid.add(b.uid, b.location.0, b.location.1);
            // TODO(exact): Dictionary.Add throws on a duplicate uid (after the grid add).
            self.uid_item_mapping.insert(b.uid, b.expiry_time);
            self.item_expiry_tracking.insert(b.expiry_time, b);
            return;
        }
    }

    /// port: BuriedItems.HandleDuplicateExpiryTimes
    #[crate::probe::hit]
    pub fn handle_duplicate_expiry_times(&mut self, b: &mut BuriedItem) {
        let num = b.expiry_time;
        match self.last_expiry_time {
            Some((last, modified)) if last == num => {
                let mut n = modified + 1;
                while self.item_expiry_tracking.contains_key(&n) {
                    n += 1;
                }
                self.last_expiry_time = Some((num, n));
                b.expiry_time = n;
            }
            _ => self.last_expiry_time = Some((num, num)),
        }
    }

    /// port: BuriedItems.PruneExpiredItems
    #[crate::probe::hit]
    pub fn prune_expired_items(&mut self, now_ms: i64) {
        let Some(first) = self.item_expiry_tracking.values().next() else { return };
        if first.expiry_time > now_ms {
            return;
        }
        let expired: Vec<i64> = self.item_expiry_tracking.range(..=now_ms).map(|(&k, _)| k).collect();
        if expired.is_empty() {
            return;
        }
        for k in expired {
            if let Some(b) = self.item_expiry_tracking.get(&k).cloned() {
                self.unregister(&b);
            }
        }
    }

    /// port: BuriedItems.UnregisterItem(BuriedItem)
    #[crate::probe::hit]
    pub fn unregister(&mut self, b: &BuriedItem) {
        self.grid.remove(&b.uid);
        self.item_expiry_tracking.remove(&b.expiry_time);
        self.uid_item_mapping.remove(&b.uid);
    }

    /// port: BuriedItems.UnregisterItem(System.UInt64)
    #[crate::probe::hit]
    pub fn unregister_uid(&mut self, uid: u64) {
        let found = if uid == 0 { None } else { self.uid_item_mapping.get(&uid).and_then(|k| self.item_expiry_tracking.get(k)).cloned() };
        match found {
            Some(b) => self.unregister(&b),
            None => tracing::error!("Couldn't find buried item with ID {uid}"),
        }
    }

    /// port: BuriedItems.Clear
    #[crate::probe::hit]
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// port: BuriedItems.DoUpdate
    #[crate::probe::hit]
    pub fn do_update(&mut self, now_ms: i64) {
        self.prune_expired_items(now_ms);
    }

    /// port: BuriedItems.AddItems — the buried items in the 64 m query around `(x, z)` with an item id,
    /// as `DiggableEntityLoot.ItemEntry` rows (Min = Max = 1, Weight = [`BURIED_ITEM_WEIGHT`]).
    #[crate::probe::hit]
    pub fn add_items(&self, x: f32, z: f32) -> Vec<BuriedItem> {
        let mut uids = Vec::new();
        self.grid.query(x, z, 64.0, &mut uids);
        uids.iter()
            .filter_map(|u| self.uid_item_mapping.get(u).and_then(|k| self.item_expiry_tracking.get(k)))
            .filter(|b| b.item_id.is_some())
            .cloned()
            .collect()
    }

    /// port: BuriedItems.Save — disk only (`info.msg.buriedItemStorage`).
    #[crate::probe::hit]
    pub fn save(&self, for_disk: bool, now_ms: i64) -> Option<ProtoBuriedItems> {
        if !for_disk {
            return None;
        }
        let buried_items = self
            .item_expiry_tracking
            .values()
            .filter_map(|b| {
                Some(BuriedItemsStoredBuriedItem {
                    item_id: b.item_id?,
                    skin_id: b.skin_id.unwrap_or(0),
                    expiry_time_diff: b.expiry_time - now_ms,
                    location: Vector2 { x: b.location.0, y: b.location.1 },
                    condition: b.condition.unwrap_or(-1.0),
                    uid: b.uid,
                    ownership: b.ownership_share.as_ref().map(|o| {
                        Box::new(ItemOwnershipAmount { amount: o.amount, username: o.username.clone(), reason: o.reason.clone() })
                    }),
                })
            })
            .collect();
        Some(ProtoBuriedItems { buried_items })
    }

    /// port: BuriedItems.Load — disk only, rows with a uid.
    #[crate::probe::hit]
    pub fn load(&mut self, from_disk: bool, msg: Option<&ProtoBuriedItems>, now_ms: i64) {
        let Some(m) = msg.filter(|_| from_disk) else { return };
        self.clear();
        for s in m.buried_items.iter().filter(|s| s.uid != 0) {
            self.add(create_from_stored(s, now_ms));
        }
    }
}
