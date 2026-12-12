//! `DisplayingBoxStorage` (DisplayingBoxStorage.cs): a box that shows its contents' category mix
//! to the players allowed to see it. Breadth pass: unwired; lock and privilege answers are values.

use std::collections::{HashMap, HashSet};

use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::DisplayingBoxStorage as ProtoDisplayingBox;

/// `DisplayingBoxStorage.DisplayCategory` (17 values, `Misc` last).
pub const CATEGORY_COUNT: usize = 17;
pub const CATEGORY_MISC: u8 = 16;
const AMMO: u8 = 9;
const WEAPONS: u8 = 12;
const COMPONENTS: u8 = 6;
const MEDICAL: u8 = 14;
const TOOLS: u8 = 13;
const FOOD: u8 = 15;
const CLOTHING: u8 = 10;

/// `ItemCategory` values `PreInitShared` maps.
pub mod item_category {
    pub const WEAPON: i32 = 0;
    pub const ATTIRE: i32 = 4;
    pub const TOOL: i32 = 5;
    pub const MEDICAL: i32 = 6;
    pub const FOOD: i32 = 7;
    pub const AMMUNITION: i32 = 8;
    pub const COMPONENT: i32 = 13;
}

/// The box's server fields.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DisplayingBox {
    /// `ItemCategory` → `DisplayCategory`.
    pub display_category_dict: HashMap<i32, u8>,
    /// item id → `DisplayCategory` (`displayItemOverrides`).
    pub item_category_override_dict: HashMap<i32, u8>,
    pub display_category_weights_dict: HashMap<u8, f32>,
    /// `cachedPrivilege.uid` (0 = unset).
    pub cached_privilege: u64,
    pub open_access_players: HashSet<u64>,
    pub cached_resource_proportions: Option<[f32; CATEGORY_COUNT]>,
    pub dirty_cache: bool,
    pub capacity: i32,
}

/// port: DisplayingBoxStorage.PreInitShared — `overrides` = (item id, category),
/// `weights` = (category, weight); a duplicate key throws in vanilla (TODO(exact): kept last here).
#[crate::probe::hit]
pub fn pre_init_shared(b: &mut DisplayingBox, overrides: &[(i32, u8)], weights: &[(u8, f32)]) {
    use item_category as c;
    b.display_category_dict = [
        (c::AMMUNITION, AMMO),
        (c::WEAPON, WEAPONS),
        (c::COMPONENT, COMPONENTS),
        (c::MEDICAL, MEDICAL),
        (c::TOOL, TOOLS),
        (c::FOOD, FOOD),
        (c::ATTIRE, CLOTHING),
    ]
    .into_iter()
    .collect();
    b.item_category_override_dict = overrides.iter().copied().collect();
    b.display_category_weights_dict = weights.iter().copied().collect();
}

/// port: DisplayingBoxStorage.Load
#[crate::probe::hit]
pub fn load(b: &mut DisplayingBox, msg: Option<&ProtoDisplayingBox>) {
    if let Some(m) = msg {
        b.cached_privilege = m.privelege_entity_id.0;
    }
}

/// port: DisplayingBoxStorage.FindPrivilege — `privilege` = `GetPrivilege(false)` when it is an entity.
#[crate::probe::hit]
pub fn find_privilege(b: &mut DisplayingBox, privilege: Option<u64>) {
    if let Some(p) = privilege {
        b.cached_privilege = p;
    }
}

/// port: DisplayingBoxStorage.OnParentChanging — after the base's.
#[crate::probe::hit]
pub fn on_parent_changing(b: &mut DisplayingBox, privilege: Option<u64>) {
    find_privilege(b, privilege);
}

/// port: DisplayingBoxStorage.CanUseNetworkCache — never: the save is per viewer.
#[crate::probe::hit]
pub fn can_use_network_cache() -> bool {
    false
}

/// The checks `CanShowToPlayer` makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShowCheck {
    /// The lock slot: (locked, `GetPlayerLockPermission(player)`); None = no lock.
    pub lock: Option<(bool, bool)>,
    /// `cachedPrivilege` resolved: None = unset / not valid; `Some(None)` = destroyed or not an
    /// `IPrivilege`; `Some(Some(authed))` otherwise.
    pub privilege: Option<Option<bool>>,
    pub player: u64,
}

/// port: DisplayingBoxStorage.CanShowToPlayer
#[crate::probe::hit]
pub fn can_show_to_player(b: &DisplayingBox, c: ShowCheck) -> bool {
    if c.lock == Some((true, true)) {
        return true;
    }
    match c.privilege {
        Some(None) => return b.open_access_players.contains(&c.player),
        Some(Some(authed)) => return authed,
        None => {}
    }
    c.lock.is_none()
}

/// port: DisplayingBoxStorage.OnInventoryDirty — after the base's.
#[crate::probe::hit]
pub fn on_inventory_dirty(b: &mut DisplayingBox) {
    b.dirty_cache = true;
}

/// port: DisplayingBoxStorage.GetCategoryForItem
#[crate::probe::hit]
pub fn get_category_for_item(b: &DisplayingBox, item_id: i32, category: i32) -> u8 {
    if let Some(&c) = b.item_category_override_dict.get(&item_id) {
        return c;
    }
    b.display_category_dict.get(&category).copied().unwrap_or(CATEGORY_MISC)
}

/// port: DisplayingBoxStorage.BuildCategorySlotCache — `items` = (item id, `ItemCategory`) per `itemList` entry.
#[crate::probe::hit]
pub fn build_category_slot_cache(b: &DisplayingBox, items: &[(i32, i32)]) -> HashMap<u8, i32> {
    let mut cache = HashMap::new();
    for &(id, cat) in items {
        *cache.entry(get_category_for_item(b, id, cat)).or_insert(0) += 1;
    }
    cache
}

/// port: DisplayingBoxStorage.GetResourceCategoryProportion — slots over capacity, times its custom weight.
#[crate::probe::hit]
pub fn get_resource_category_proportion(b: &DisplayingBox, cache: &HashMap<u8, i32>, category: u8) -> f32 {
    let num = cache.get(&category).copied().unwrap_or(0);
    let mut num2 = (f64::from(num as f32) / f64::from(b.capacity as f32)) as f32;
    if let Some(&w) = b.display_category_weights_dict.get(&category) {
        num2 = (f64::from(num2) * f64::from(w)) as f32;
    }
    num2
}

/// port: DisplayingBoxStorage.GetResourceProportions — appends the 17 proportions; true = the cache was clean.
#[crate::probe::hit]
pub fn get_resource_proportions(b: &mut DisplayingBox, items: &[(i32, i32)], proportions: &mut Vec<f32>) -> bool {
    if !b.dirty_cache
        && let Some(c) = b.cached_resource_proportions
    {
        proportions.extend_from_slice(&c);
        return true;
    }
    let cache = build_category_slot_cache(b, items);
    let mut out = [0.0; CATEGORY_COUNT];
    for (i, o) in out.iter_mut().enumerate() {
        *o = get_resource_category_proportion(b, &cache, i as u8);
    }
    b.cached_resource_proportions = Some(out);
    b.dirty_cache = false;
    proportions.extend_from_slice(&out);
    false
}

/// port: DisplayingBoxStorage.Save — `show` = a connection's player passing [`can_show_to_player`].
#[crate::probe::hit]
pub fn save(b: &mut DisplayingBox, for_disk: bool, show: bool, items: &[(i32, i32)]) -> ProtoDisplayingBox {
    let mut m = ProtoDisplayingBox::default();
    if (for_disk || show) && b.cached_privilege != 0 {
        m.privelege_entity_id = NetworkableId(b.cached_privilege);
    }
    if !for_disk && show {
        get_resource_proportions(b, items, &mut m.resources);
    }
    m
}
