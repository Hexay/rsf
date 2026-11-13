//! The C ABI between rsf-plugins and the managed host (dotnet/RsfHost/Native.cs mirrors it;
//! bump `ABI_VERSION` on any layout change). Every call is on the sim thread; the managed side
//! catches its own exceptions, the host callbacks catch panics.

use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::hooks::{Hook, set_subscribed};
pub use crate::outbox::{EntityWrite, ItemGive, PacketAbi};
pub use crate::world::{EntityInfo, SkyTime};
use crate::world::read_view;

pub const ABI_VERSION: u32 = 5;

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
    /// OnCollectiblePickup's `eat`; CanBuild's socket-free bit.
    pub flag: i32,
    /// CanBuild's construction prefab id.
    pub prefab: u32,
    /// CanBuild's target position.
    pub position: [f32; 3],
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
#[derive(Default)]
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

extern "C" fn log(level: i32, msg: Str) {
    guarded(|| {
        let m = arg(msg);
        match level {
            0 => tracing::debug!("[plugins] {m}"),
            1 => tracing::info!("[plugins] {m}"),
            2 => tracing::warn!("[plugins] {m}"),
            _ => tracing::error!("[plugins] {m}"),
        }
    })
}

extern "C" fn hook_subscribed(name: Str, on: u8) {
    guarded(|| {
        if let Some(h) = Hook::from_name(&arg(name)) {
            set_subscribed(h, on != 0);
        }
    })
}

extern "C" fn entities(out: *mut EntityInfo, cap: usize) -> usize {
    let mut all = Vec::new();
    guarded(|| {
        read_view(|v| v.entities(&mut all));
    });
    if !out.is_null() {
        // SAFETY: the managed side passes a buffer of `cap` EntityInfo.
        let buf = unsafe { std::slice::from_raw_parts_mut(out, cap) };
        let n = cap.min(all.len());
        buf[..n].copy_from_slice(&all[..n]);
    }
    all.len()
}

extern "C" fn entity(net_id: u64, out: *mut EntityInfo) -> u8 {
    let mut found = None;
    guarded(|| found = read_view(|v| v.entity(net_id)).flatten());
    match (found, out.is_null()) {
        (Some(e), false) => {
            // SAFETY: `out` points at one EntityInfo.
            unsafe { *out = e };
            1
        }
        _ => 0,
    }
}

extern "C" fn sky(out: *mut SkyTime) -> u8 {
    let mut found = None;
    guarded(|| found = read_view(|v| v.sky()).flatten());
    match (found, out.is_null()) {
        (Some(t), false) => {
            // SAFETY: `out` points at one SkyTime.
            unsafe { *out = t };
            1
        }
        _ => 0,
    }
}

pub fn host_api() -> HostApi {
    use crate::outbox::{chat, client_command, entity_write, give_item, reply, run_console, send_packet, send_snapshot, set_sky};
    HostApi {
        abi_version: ABI_VERSION,
        log,
        reply,
        run_console,
        chat,
        hook_subscribed,
        client_command,
        entities,
        entity,
        sky,
        set_sky,
        entity_write,
        give_item,
        send_packet,
        send_snapshot,
    }
}
