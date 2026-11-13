//! The C ABI between rsf-plugins and the managed host (dotnet/RsfHost/Native.cs mirrors it;
//! bump `ABI_VERSION` on any layout change). Every call is on the sim thread; the managed side
//! catches its own exceptions, the host callbacks catch panics.

use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::hooks::{Hook, set_subscribed};

pub const ABI_VERSION: u32 = 2;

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
}

pub type InitFn = unsafe extern "C" fn(*const HostApi, *mut ManagedApi) -> i32;

/// What plugins asked the server to do during one managed call.
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Effects {
    pub replies: Vec<String>,
    pub console: Vec<String>,
    /// (user id, message); user 0 = everyone.
    pub chat: Vec<(u64, String)>,
    /// (user id, built command line) to run on that client.
    pub client_commands: Vec<(u64, String)>,
}

thread_local! {
    static OUTBOX: RefCell<Effects> = RefCell::default();
}

pub fn take_effects() -> Effects {
    OUTBOX.with(|o| std::mem::take(&mut *o.borrow_mut()))
}

fn guarded(f: impl FnOnce()) {
    if catch_unwind(AssertUnwindSafe(f)).is_err() {
        tracing::error!("plugins: panic in a host callback");
    }
}

/// A string argument of a host callback.
fn arg(s: Str) -> String {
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

extern "C" fn reply(msg: Str) {
    guarded(|| OUTBOX.with(|o| o.borrow_mut().replies.push(arg(msg))))
}

extern "C" fn run_console(line: Str) {
    guarded(|| OUTBOX.with(|o| o.borrow_mut().console.push(arg(line))))
}

extern "C" fn chat(user_id: u64, msg: Str) {
    guarded(|| OUTBOX.with(|o| o.borrow_mut().chat.push((user_id, arg(msg)))))
}

extern "C" fn client_command(user_id: u64, line: Str) {
    guarded(|| OUTBOX.with(|o| o.borrow_mut().client_commands.push((user_id, arg(line)))))
}

extern "C" fn hook_subscribed(name: Str, on: u8) {
    guarded(|| {
        if let Some(h) = Hook::from_name(&arg(name)) {
            set_subscribed(h, on != 0);
        }
    })
}

pub fn host_api() -> HostApi {
    HostApi { abi_version: ABI_VERSION, log, reply, run_console, chat, hook_subscribed, client_command }
}
