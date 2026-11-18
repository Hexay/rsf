//! The world-read host callbacks (`HostApi`): each serves the current [`WorldView`], or nothing
//! outside one. Players' metabolism and inventory mirror into their proxies (RsfHost/PlayerSync.cs).

use crate::abi::guarded;
use crate::world::{EntityInfo, SkyTime, Terrain, WeatherInfo, WorldView, read_view};

/// One inventory item (RsfHost/PlayerSync.cs `ItemInfo`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ItemInfo {
    pub uid: u64,
    pub skin: u64,
    pub item_id: i32,
    pub amount: i32,
    /// 0 main, 1 belt, 2 wear.
    pub container: i32,
    pub slot: i32,
    /// 0 / 0 without a condition.
    pub condition: f32,
    pub max_condition: f32,
    /// The item's held entity's net id (0 = none).
    pub held: u64,
    /// `instanceData.blueprintTarget` / `dataInt` (0 without instance data).
    pub blueprint_target: i32,
    pub data_int: i32,
}

/// One `ItemCraftTask` of a player's queue (RsfHost/PlayerSync.cs `CraftInfo`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CraftInfo {
    /// `blueprint.targetItem.itemid`.
    pub item_id: i32,
    pub amount: i32,
    pub task_uid: i32,
    pub skin: i32,
    pub num_crafted: i32,
    /// 1 = `cancelled`.
    pub cancelled: i32,
    /// `endTime`, sim seconds (0 until it starts).
    pub end_time: f32,
}

/// `PlayerMetabolism`'s attributes in the order the host reads them (PlayerSync.cs `attrs`; the
/// server's `Metabolism::all_mut`); each is (value, min, max). `WRITE_METABOLISM`'s `flags`
/// indexes this.
pub const METABOLISM: [&str; 13] = [
    "calories",
    "hydration",
    "heartrate",
    "poison",
    "radiation_level",
    "radiation_poison",
    "temperature",
    "oxygen",
    "bleeding",
    "wetness",
    "dirtyness",
    "comfort",
    "pending_health",
];

pub type Metabolism = [[f32; 3]; METABOLISM.len()];

/// What `read` lists, copied into the managed buffer `out` (`cap` long); how many there are.
fn fill<T: Copy>(out: *mut T, cap: usize, read: impl FnOnce(&mut dyn WorldView, &mut Vec<T>)) -> usize {
    let mut all = Vec::new();
    guarded(|| {
        read_view(|v| read(v, &mut all));
    });
    if !out.is_null() {
        // SAFETY: the managed side passes a buffer of `cap` T.
        let buf = unsafe { std::slice::from_raw_parts_mut(out, cap) };
        let n = cap.min(all.len());
        buf[..n].copy_from_slice(&all[..n]);
    }
    all.len()
}

/// What `read` finds, into the managed `out`; 1 = found.
fn one<T>(out: *mut T, read: impl FnOnce(&mut dyn WorldView) -> Option<T>) -> u8 {
    let mut found = None;
    guarded(|| found = read_view(read).flatten());
    match (found, out.is_null()) {
        (Some(v), false) => {
            // SAFETY: `out` points at one T.
            unsafe { *out = v };
            1
        }
        _ => 0,
    }
}

pub(crate) extern "C" fn entities(out: *mut EntityInfo, cap: usize) -> usize {
    fill(out, cap, |v, all| v.entities(all))
}

pub(crate) extern "C" fn group_subscribers(group: u32, out: *mut u64, cap: usize) -> usize {
    fill(out, cap, |v, all| v.subscribers(group, all))
}

pub(crate) extern "C" fn inventory(user_id: u64, out: *mut ItemInfo, cap: usize) -> usize {
    fill(out, cap, |v, all| v.inventory(user_id, all))
}

pub(crate) extern "C" fn container(net_id: u64, capacity: *mut i32, out: *mut ItemInfo, cap: usize) -> usize {
    let mut found = -1;
    let n = fill(out, cap, |v, all| found = v.container(net_id, all).unwrap_or(-1));
    if !capacity.is_null() {
        // SAFETY: `capacity` points at one i32.
        unsafe { *capacity = found };
    }
    n
}

pub(crate) extern "C" fn spawn_populations(out: *mut u8, cap: usize) -> usize {
    fill(out, cap, |v, all| v.spawn_populations(all))
}

pub(crate) extern "C" fn world_prefabs(out: *mut u8, cap: usize) -> usize {
    fill(out, cap, |v, all| v.world_prefabs(all))
}

pub(crate) extern "C" fn craft_queue(user_id: u64, out: *mut CraftInfo, cap: usize) -> usize {
    fill(out, cap, |v, all| v.craft_queue(user_id, all))
}

pub(crate) extern "C" fn magazine(net_id: u64, out: *mut [i32; 3]) -> u8 {
    one(out, |v| v.magazine(net_id))
}

pub(crate) extern "C" fn livestock(net_id: u64, out: *mut [i32; 2]) -> u8 {
    one(out, |v| v.livestock(net_id))
}

/// `set` = 0: read only. Returns the value's full length, -1 for an unknown convar.
pub(crate) extern "C" fn convar(name: crate::abi::Str, value: crate::abi::Str, set: u8, out: *mut u8, cap: usize) -> isize {
    let (name, value) = (crate::abi::arg(name), crate::abi::arg(value));
    let mut found = None;
    guarded(|| found = read_view(|v| v.convar(&name.to_lowercase(), (set != 0).then_some(value.as_str()))).flatten());
    let Some(s) = found else { return -1 };
    if !out.is_null() {
        // SAFETY: the managed side passes a buffer of `cap` bytes.
        let buf = unsafe { std::slice::from_raw_parts_mut(out, cap) };
        let n = cap.min(s.len());
        buf[..n].copy_from_slice(&s.as_bytes()[..n]);
    }
    s.len() as isize
}

pub(crate) extern "C" fn water_factor(net_id: u64) -> f32 {
    let mut f = 0.0;
    guarded(|| f = read_view(|v| v.water_factor(net_id)).unwrap_or(0.0));
    f
}

pub(crate) extern "C" fn team(key: u64, by_user: u8, out: *mut u64, cap: usize) -> usize {
    fill(out, cap, |v, all| v.team(key, by_user != 0, all))
}

pub(crate) extern "C" fn entity(net_id: u64, out: *mut EntityInfo) -> u8 {
    one(out, |v| v.entity(net_id))
}

pub(crate) extern "C" fn player(user_id: u64, out: *mut EntityInfo) -> u8 {
    one(out, |v| v.player(user_id))
}

pub(crate) extern "C" fn sky(out: *mut SkyTime) -> u8 {
    one(out, |v| v.sky())
}

pub(crate) extern "C" fn weather(out: *mut WeatherInfo) -> u8 {
    one(out, |v| v.weather())
}

pub(crate) extern "C" fn terrain(kind: u8, x: f32, z: f32, out: *mut f64) -> u8 {
    one(out, |v| v.terrain(Terrain::from_u8(kind)?, x, z))
}

/// `out` holds `n` (value, min, max) triples; fewer than [`METABOLISM`] is refused.
pub(crate) extern "C" fn metabolism(user_id: u64, out: *mut f32, n: usize) -> u8 {
    if n < METABOLISM.len() {
        return 0;
    }
    one(out.cast::<Metabolism>(), |v| v.metabolism(user_id))
}
