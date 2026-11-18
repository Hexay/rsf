//! The C ABI between rsf-plugins and the managed host (dotnet/RsfHost/Native.cs mirrors it;
//! bump `ABI_VERSION` on any layout change). Every call is on the sim thread; the managed side
//! catches its own exceptions, the host callbacks catch panics.

use std::panic::{AssertUnwindSafe, catch_unwind};

pub use crate::outbox::{EntityWrite, ItemGive, PacketAbi};
pub use crate::world::{EntityInfo, SkyTime};
pub use crate::reads::ItemInfo;
pub use crate::queries::{NavHit, PhysicsHit, PhysicsQuery};

pub const ABI_VERSION: u32 = 18;

/// UTF-8, not NUL-terminated; valid for the duration of the call only.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Str {
    pub ptr: *const u8,
    pub len: usize,
}

impl Str {
    pub fn of(s: &str) -> Str {
        Str { ptr: s.as_ptr(), len: s.len() }
    }

    /// SAFETY: `ptr..ptr+len` must be readable for the call.
    unsafe fn read(self) -> String {
        if self.ptr.is_null() {
            return String::new();
        }
        // SAFETY: guaranteed by the caller.
        let b = unsafe { std::slice::from_raw_parts(self.ptr, self.len) };
        String::from_utf8_lossy(b).into_owned()
    }
}

/// Callbacks the managed side may call (Rust → filled, managed → reads).
#[repr(C)]
pub struct HostApi {
    pub abi_version: u32,
    pub log: extern "C" fn(level: i32, msg: Str),
    pub reply: extern "C" fn(msg: Str),
    pub run_console: extern "C" fn(line: Str),
    pub chat: extern "C" fn(user_id: u64, msg: Str),
    /// A hook's 0 ↔ ≥1 subscribers, or a `Site` key's patched state.
    pub hook_subscribed: extern "C" fn(name: Str, on: u8),
    pub client_command: extern "C" fn(user_id: u64, line: Str),
    /// Fills up to `cap` entities; returns how many exist (call again with a bigger buffer).
    pub entities: extern "C" fn(out: *mut EntityInfo, cap: usize) -> usize,
    /// 1 = found.
    pub entity: extern "C" fn(net_id: u64, out: *mut EntityInfo) -> u8,
    /// 1 = the server has a sky clock.
    pub sky: extern "C" fn(out: *mut SkyTime) -> u8,
    /// A plugin set `TOD_Sky.Cycle`.
    pub set_sky: extern "C" fn(time: *const SkyTime),
    /// A plugin changed an entity proxy's position, flags or health.
    pub entity_write: extern "C" fn(w: *const EntityWrite),
    pub give_item: extern "C" fn(g: *const ItemGive),
    /// A packet the stand-in's `Network.Net.sv` wrote (vanilla NetWrite bytes).
    pub send_packet: extern "C" fn(p: *const PacketAbi),
    /// `BasePlayer.SendEntitySnapshot`: the server's snapshot of `net_id` to that player.
    pub send_snapshot: extern "C" fn(user_id: u64, net_id: u64),
    /// The stand-in body of a routed method (`sites::original`).
    pub original: extern "C" fn(call: *mut RouteAbi),
    /// Fills up to `cap` SteamIDs of `group`'s subscribers; returns how many there are.
    pub group_subscribers: extern "C" fn(group: u32, out: *mut u64, cap: usize) -> usize,
    /// A player's entity by SteamID; 1 = found.
    pub player: extern "C" fn(user_id: u64, out: *mut EntityInfo) -> u8,
    /// A player's `reads::METABOLISM` (value, min, max) triples; `n` = how many fit. 1 = found.
    pub metabolism: extern "C" fn(user_id: u64, out: *mut f32, n: usize) -> u8,
    /// Fills up to `cap` of a player's items (main, belt, wear); returns how many there are.
    pub inventory: extern "C" fn(user_id: u64, out: *mut ItemInfo, cap: usize) -> usize,
    /// A team by id (`by_user` = 0) or a player's team by SteamID: fills `[id, leader, members…]`
    /// up to `cap`; returns the full length (0 = none).
    pub team: extern "C" fn(key: u64, by_user: u8, out: *mut u64, cap: usize) -> usize,
    /// `TerrainMeta` map `kind` (`world::Terrain`) at world x/z into `out`; 1 = sampled.
    pub terrain: extern "C" fn(kind: u8, x: f32, z: f32, out: *mut f64) -> u8,
    /// A `Physics` query: fills up to `cap` hits; returns how many there are.
    pub physics: extern "C" fn(q: *const PhysicsQuery, out: *mut PhysicsHit, cap: usize) -> usize,
    /// `NavMesh.SamplePosition`; 1 = found.
    pub nav_sample: extern "C" fn(pos: *const [f32; 3], max_distance: f32, area_mask: i32, out: *mut NavHit) -> u8,
    /// Spawns `prefab_id` at `pose` (position, Euler degrees) now; 1 = spawned.
    pub spawn: extern "C" fn(prefab_id: u32, pose: *const [f32; 6], out: *mut EntityInfo) -> u8,
    /// A storage entity's items (`container` 0) up to `cap` and its capacity (-1: none); how many.
    pub container: extern "C" fn(net_id: u64, capacity: *mut i32, out: *mut ItemInfo, cap: usize) -> usize,
    /// A plugin's edit of a storage entity's container: its whole new contents.
    pub set_container: extern "C" fn(net_id: u64, capacity: i32, items: *const ItemInfo, n: usize),
    /// `SpawnHandler`'s populations as JSON (UTF-8, up to `cap` bytes); returns the full length.
    pub spawn_populations: extern "C" fn(out: *mut u8, cap: usize) -> usize,
    /// A plugin's SpawnHandler edit or call (`Effects::spawn_commands`).
    pub spawn_command: extern "C" fn(cmd: Str),
    /// A player's `WaterFactor()` (0 for anything else).
    pub water_factor: extern "C" fn(net_id: u64) -> f32,
    /// The map's `WorldSerialization.world.prefabs`, packed (`WorldView::world_prefabs`); returns
    /// the full length.
    pub world_prefabs: extern "C" fn(out: *mut u8, cap: usize) -> usize,
    /// A gun's `primaryMagazine` as (capacity, contents, ammo item id); 1 = it has one.
    pub magazine: extern "C" fn(net_id: u64, out: *mut [i32; 3]) -> u8,
    /// A server convar (`set` 1: set to `value` first); fills up to `cap` bytes of its value and
    /// returns the full length, -1 for an unknown name.
    pub convar: extern "C" fn(name: Str, value: Str, set: u8, out: *mut u8, cap: usize) -> isize,
    /// Fills up to `cap` of a player's craft queue; returns how many there are.
    pub craft_queue: extern "C" fn(user_id: u64, out: *mut crate::reads::CraftInfo, cap: usize) -> usize,
    /// The server's `Climate` weather; 1 = it has one.
    pub weather: extern "C" fn(out: *mut crate::world::WeatherInfo) -> u8,
    /// A livestock animal's (`Genes`, `IsMale`); 1 = it is one.
    pub livestock: extern "C" fn(net_id: u64, out: *mut [i32; 2]) -> u8,
}

/// A Harmony-routed call (`sites::Route`); strings valid for the call.
#[repr(C)]
pub struct RouteAbi {
    /// `Site::key`.
    pub site: Str,
    pub ent: u64,
    pub other: u64,
    pub vec: [f32; 3],
    pub vec2: [f32; 3],
    pub f: [f32; 2],
    pub i: [i64; 2],
    pub s: [Str; 3],
    /// A non-void site's result (bool = 0/1): our port's into the stand-in body (`original`),
    /// the patched method's out of `routed`.
    pub ret: f64,
}

/// `HitInfo` of a damage hook. `damage` (`damageTypes.types`, `damage_len` entries) is in/out:
/// plugins scale it in place.
#[repr(C)]
pub struct HitAbi {
    pub damage: *mut f32,
    pub damage_len: u32,
    pub hit_position: [f32; 3],
    pub hit_bone: u32,
    /// `Weapon`'s prefab id (0 = none).
    pub weapon_prefab: u32,
}

/// An `Item` a hook passes (OnDispenserGather, OnDispenserBonus): plugins change it in place.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HookItem {
    pub item_id: i32,
    pub amount: i32,
    pub skin: u64,
}

/// One hook call's arguments beyond the entity; each pointer may be null. What each hook reads:
/// dotnet/RsfHost/EntityHooks.cs.
#[repr(C)]
pub struct HookAbi {
    pub ent: *const EntityInfo,
    /// The attacker, initiator, looter or builder.
    pub other: *const EntityInfo,
    /// A third entity (CanBuild's target entity, OnEntityBuilt's new entity).
    pub third: *const EntityInfo,
    pub hit: *mut HitAbi,
    pub item: *mut HookItem,
    /// In: OnCollectiblePickup's `eat`; CanBuild's socket-free bit. Out: a plugin's `bool` result
    /// (0/1), else -1.
    pub flag: i32,
    /// CanBuild's construction prefab id; OnStructureUpgrade's grade.
    pub prefab: u32,
    /// CanBuild's target position; OnPlayerHealthChange's (old, new, 0).
    pub position: [f32; 3],
    /// OnStructureUpgrade's skin; CanMoveItem's item uid; a team hook's other SteamID;
    /// OnCupboardAssign's SteamID.
    pub value: u64,
    /// A team hook's team id (`team` reads it); CanMoveItem's target container id.
    pub value2: u64,
    /// CanMoveItem's (slot, amount, modifier); OnTeamMemberInvite's offline bit in `[0]`; a
    /// player hook's (rsf-server plugins/player_hooks.rs).
    pub ints: [i32; 3],
    /// OnItemAction's action.
    pub text: Str,
    /// OnPlayerVoice's data (null when empty). An `Args::buffer` is writable up to `value2` bytes;
    /// the managed side writes a replacement there and its length in `bytes_len`.
    pub bytes: *const u8,
    pub bytes_len: usize,
    /// OnCollectiblePickup's `itemList` (amounts changed in place by plugins); null when empty.
    pub items: *mut HookItem,
    pub items_len: usize,
}

/// Paths and identity the managed side boots Oxide with.
#[repr(C)]
pub struct BootConfig {
    /// Oxide's root: plugins/, config/, data/, lang/, logs/ beneath it.
    pub root: Str,
    /// The host assemblies (RsfHost, Oxide.*, the stand-in, Roslyn).
    pub host_dir: Str,
    pub server_name: Str,
    /// `Hook` names, newline-separated: the hooks whose subscription changes are reported.
    pub hooks: Str,
    /// `key=value` lines: server convars and build info the stand-in reports (Settings::info).
    pub info: Str,
}

/// Who ran a console line or said a chat line.
#[repr(C)]
pub struct CommandCall {
    pub line: Str,
    /// 0 for the server console / RCON.
    pub user_id: u64,
    pub user_name: Str,
    pub auth_level: i32,
    pub source: i32,
    /// Chat: vanilla's `ConVar.Chat.ChatChannel`; console: 0.
    pub channel: i32,
}

pub const SOURCE_SERVER: i32 = 0;
pub const SOURCE_RCON: i32 = 1;
pub const SOURCE_CLIENT: i32 = 2;

/// Entry points the managed `Init` fills. Each returns < 0 on a managed exception (already logged).
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct ManagedApi {
    pub boot: Option<unsafe extern "C" fn(*const BootConfig) -> i32>,
    pub frame: Option<unsafe extern "C" fn(now: f64) -> i32>,
    pub server_initialized: Option<unsafe extern "C" fn() -> i32>,
    pub server_save: Option<unsafe extern "C" fn() -> i32>,
    pub shutdown: Option<unsafe extern "C" fn() -> i32>,
    /// 1 = a plugin handled it, 0 = not a plugin command.
    pub console: Option<unsafe extern "C" fn(*const CommandCall) -> i32>,
    /// 1 = a plugin (or a chat command) took the line: do not broadcast it.
    pub chat: Option<unsafe extern "C" fn(*const CommandCall) -> i32>,
    /// `line` = the player's address.
    pub player_connected: Option<unsafe extern "C" fn(*const CommandCall) -> i32>,
    /// `line` = the disconnect reason.
    pub player_disconnected: Option<unsafe extern "C" fn(*const CommandCall) -> i32>,
    /// Replies one JSON line: loaded plugins, plugin errors, stand-in members hit (`modscan:load`).
    pub report: Option<unsafe extern "C" fn() -> i32>,
    /// An entity hook (`Hook` index). 1 = a plugin returned non-null (vanilla's call site skips
    /// its default).
    pub entity_hook: Option<unsafe extern "C" fn(hook: u32, args: *mut HookAbi) -> i32>,
    /// Calls the patched stand-in method. 1 = called, 0 = no proxy for it (the port runs itself).
    pub routed: Option<unsafe extern "C" fn(call: *mut RouteAbi) -> i32>,
    /// `line` = the client's address. 1 = refused (IOnUserApprove returned non-null).
    pub user_approve: Option<unsafe extern "C" fn(*const CommandCall) -> i32>,
}

pub type InitFn = unsafe extern "C" fn(*const HostApi, *mut ManagedApi) -> i32;

pub(crate) fn guarded(f: impl FnOnce()) {
    if catch_unwind(AssertUnwindSafe(f)).is_err() {
        tracing::error!("plugins: panic in a host callback");
    }
}

/// A string argument of a host callback.
pub(crate) fn arg(s: Str) -> String {
    // SAFETY: the managed side passes a pinned UTF-8 buffer that lives for the callback.
    unsafe { s.read() }
}

