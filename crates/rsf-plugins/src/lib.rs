//! Oxide/uMod plugin host: CoreCLR embedded through hostfxr (dlopened only when plugins are
//! enabled), running dotnet/RsfHost on the caller's (sim) thread. See docs/server/PLUGINS.md.

pub mod abi;
mod altstack;
mod args;
pub mod hooks;
mod host_api;
mod hostfxr;
mod outbox;
mod queries;
mod reads;
pub mod sites;
pub mod spawns;
mod world;

use std::path::{Path, PathBuf};

pub use abi::{CommandCall, HookItem, SOURCE_CLIENT, SOURCE_RCON, SOURCE_SERVER};
use abi::{BootConfig, HitAbi, HookAbi, InitFn, ManagedApi, Str};
use host_api::host_api;
pub use outbox::{ContainerSet, EntityWrite, Effects, ItemGive, Packet, take_container_sets, WRITE_FLAGS, WRITE_HEALTH, WRITE_MAGAZINE, WRITE_METABOLISM, WRITE_POSITION};
pub use reads::{CraftInfo, ItemInfo, METABOLISM, Metabolism};
pub use queries::{COLLIDER_ENTITY, COLLIDER_STATIC, COLLIDER_TERRAIN, COLLIDER_WATER, NavHit, PhysicsHit, PhysicsKind, PhysicsQuery};
use outbox::take_effects;

/// What the managed call in flight queued so far: a routed body applies its prefixes' effects
/// before it runs (`WorldView::own_body`).
pub fn take_prefix_effects() -> Effects {
    take_effects()
}
pub use hooks::{Hook, subscribed};
pub use sites::{Route, Site, patched};
pub use world::{EntityInfo, NO_GROUP, SkyTime, Terrain, WeatherInfo, WorldView, with_view};

pub use args::{Args, Hit, HookOut};

const HOST_ASSEMBLY: &str = "RsfHost";
const ENTRY_TYPE: &str = "RsfHost.Entry, RsfHost";
/// Room an `Args::buffer` gets for a plugin's longer replacement; one that does not fit is dropped.
const BUFFER_SPARE: usize = 64 * 1024;

pub struct Settings {
    /// Oxide's root directory (plugins/, config/, data/, lang/, logs/).
    pub root: PathBuf,
    /// The built host: RsfHost.dll + runtimeconfig, Oxide, stand-in, Roslyn.
    pub host_dir: PathBuf,
    pub server_name: String,
    /// What the stand-in reports: `server.<convar>` (hostname, ip, port, maxplayers, identity…),
    /// `rsf.savefile` (World.SaveFileName), `rsf.build` (BuildInfo number).
    pub info: Vec<(String, String)>,
}

/// Who issued a console or chat line.
pub struct Caller<'a> {
    pub user_id: u64,
    pub user_name: &'a str,
    pub auth_level: i32,
    pub source: i32,
}

impl Caller<'static> {
    pub const SERVER: Caller<'static> = Caller { user_id: 0, user_name: "", auth_level: 2, source: SOURCE_SERVER };
}

type CallFn = unsafe extern "C" fn(*const CommandCall) -> i32;

thread_local! {
    static RUNNING: std::cell::Cell<Option<(hostfxr::Runtime, ManagedApi)>> = const { std::cell::Cell::new(None) };
}

/// The managed host. Not `Send`: every call must stay on the thread that started it.
pub struct PluginHost {
    _runtime: hostfxr::Runtime,
    api: ManagedApi,
    _not_send: std::marker::PhantomData<*const ()>,
}

/// .NET is usable here: a runtime install and the built host directory.
pub fn available(host_dir: &Path) -> bool {
    hostfxr::dotnet_root().is_some() && host_dir.join(format!("{HOST_ASSEMBLY}.dll")).is_file()
}

impl PluginHost {
    /// Starts the runtime, hands over the ABI, boots Oxide and loads `<root>/plugins/*.cs`.
    pub fn start(s: &Settings) -> Result<(PluginHost, Effects), String> {
        std::fs::create_dir_all(s.root.join("plugins")).map_err(|e| format!("{}: {e}", s.root.display()))?;
        altstack::ensure_large()?;
        // hostfxr and LoadFromAssemblyPath need absolute paths (the default is cwd-relative).
        let host_dir = std::fs::canonicalize(&s.host_dir).map_err(|e| format!("{}: {e}", s.host_dir.display()))?;
        let runtime = hostfxr::Runtime::start(&host_dir, HOST_ASSEMBLY)?;
        let init = runtime.function(ENTRY_TYPE, "Init")?;
        // SAFETY: Entry.Init is `[UnmanagedCallersOnly] int Init(HostApi*, ManagedApi*)`.
        let init: InitFn = unsafe { std::mem::transmute::<*mut std::ffi::c_void, InitFn>(init) };
        let host = host_api();
        let mut api = ManagedApi::default();
        // SAFETY: both pointers are valid for the call; the managed side copies HostApi.
        let rc = unsafe { init(&host, &mut api) };
        if rc != 0 {
            return Err(format!("RsfHost.Entry.Init failed ({rc}): ABI {} expected", abi::ABI_VERSION));
        }
        let h = PluginHost { _runtime: runtime, api, _not_send: std::marker::PhantomData };
        RUNNING.set(Some((runtime, api)));
        let (root, dir) = (s.root.to_string_lossy(), host_dir.to_string_lossy());
        let hooks = Hook::ALL.iter().map(|h| h.name()).collect::<Vec<_>>().join("\n");
        let info = s.info.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("\n");
        let cfg = BootConfig {
            root: Str::of(&root),
            host_dir: Str::of(&dir),
            server_name: Str::of(&s.server_name),
            hooks: Str::of(&hooks),
            info: Str::of(&info),
        };
        let boot = h.api.boot.ok_or("RsfHost did not export boot")?;
        // SAFETY: cfg's strings outlive the call.
        let rc = unsafe { boot(&cfg) };
        let fx = take_effects();
        if rc < 0 {
            return Err("Oxide boot failed (see the [plugins] log)".into());
        }
        Ok((h, fx))
    }

    /// Oxide's frame: timers, plugin hot reload, queued continuations.
    pub fn frame(&mut self, now: f64) -> Effects {
        // Gotcha: boot may run on another thread than the sim's; `lent` reads this thread's copy.
        RUNNING.set(Some((self._runtime, self.api)));
        // SAFETY: a managed export filled by Init, called on the starting thread.
        Self::call(self.api.frame, |f| unsafe { f(now) });
        take_effects()
    }

    pub fn server_initialized(&mut self) -> Effects {
        // SAFETY: as `frame`.
        Self::call(self.api.server_initialized, |f| unsafe { f() });
        take_effects()
    }

    pub fn server_save(&mut self) -> Effects {
        // SAFETY: as `frame`.
        Self::call(self.api.server_save, |f| unsafe { f() });
        take_effects()
    }

    /// Unloads every plugin (Unload hooks, config/data saves).
    pub fn shutdown(&mut self) -> Effects {
        // SAFETY: as `frame`.
        Self::call(self.api.shutdown, |f| unsafe { f() });
        hooks::clear_all();
        sites::clear_all();
        RUNNING.set(None);
        take_effects()
    }

    /// The running host while a routed method's own body runs (`sites::original`): the caller's
    /// host is out for the managed call, and hooks in that body fire as vanilla's do.
    pub fn lent() -> Option<PluginHost> {
        let (runtime, api) = RUNNING.get().filter(|_| sites::in_body())?;
        Some(PluginHost { _runtime: runtime, api, _not_send: std::marker::PhantomData })
    }

    /// JSON: plugins, loader errors, error/warning lines, stand-in members hit (`modscan:load`).
    pub fn report(&mut self) -> Option<String> {
        // SAFETY: as `frame`.
        Self::call(self.api.report, |f| unsafe { f() });
        take_effects().replies.pop()
    }

    /// A console line; `Some` when a plugin command took it or a plugin blocked it (replies in
    /// `Effects::replies`).
    pub fn console(&mut self, line: &str, who: &Caller) -> Option<Effects> {
        self.command(self.api.console, line, who, 0)
    }

    /// A player's chat line (`/command`s included); `Some` = do not broadcast it.
    pub fn chat(&mut self, line: &str, who: &Caller, channel: i32) -> Option<Effects> {
        self.command(self.api.chat, line, who, channel)
    }

    /// IOnPlayerConnected; `address` = the client's `ip:port`.
    pub fn player_connected(&mut self, who: &Caller, address: &str) -> Effects {
        self.command(self.api.player_connected, address, who, 0).unwrap_or_default()
    }

    /// IOnUserApprove; `address` = the client's `ip:port`. `true` = a plugin refused the
    /// connection; the reason it passed to `ConnectionAuth.Reject` (if any) is the first reply.
    pub fn user_approve(&mut self, who: &Caller, address: &str) -> (bool, Effects) {
        let (rc, fx) = self.command_rc(self.api.user_approve, address, who, 0);
        (rc == 1, fx)
    }

    /// OnPlayerDisconnected.
    pub fn player_disconnected(&mut self, who: &Caller, reason: &str) -> Effects {
        self.command(self.api.player_disconnected, reason, who, 0).unwrap_or_default()
    }

    /// An entity hook (spawn, kill, damage, loot, gather, build…); true = a plugin returned
    /// non-null, so the call site skips vanilla's default.
    pub fn entity_hook(&mut self, hook: Hook, ent: &EntityInfo, args: Args) -> HookOut {
        let mut hit = args.hit.map(|h| HitAbi {
            damage: h.damage.as_mut_ptr(),
            damage_len: h.damage.len() as u32,
            hit_position: h.position,
            hit_bone: h.bone,
            weapon_prefab: h.weapon_prefab,
        });
        let ptr = |e: &Option<EntityInfo>| e.as_ref().map_or(std::ptr::null(), |e| e as *const EntityInfo);
        let mut buffer = args.buffer;
        let (bytes, bytes_len, value2) = match buffer.as_mut() {
            Some(b) => {
                b.reserve(BUFFER_SPARE);
                (b.as_mut_ptr() as *const u8, b.len(), b.capacity() as u64)
            }
            None if args.bytes.is_empty() => (std::ptr::null(), 0, args.value2),
            None => (args.bytes.as_ptr(), args.bytes.len(), args.value2),
        };
        let mut abi = HookAbi {
            ent,
            other: ptr(&args.other),
            third: ptr(&args.third),
            hit: hit.as_mut().map_or(std::ptr::null_mut(), |h| h as *mut HitAbi),
            item: args.item.map_or(std::ptr::null_mut(), |i| i as *mut HookItem),
            flag: args.flag,
            prefab: args.prefab,
            position: args.position,
            value: args.value,
            value2,
            ints: args.ints,
            text: Str::of(args.text),
            bytes,
            bytes_len,
            items: if args.items.is_empty() { std::ptr::null_mut() } else { args.items.as_mut_ptr() },
            items_len: args.items.len(),
        };
        let mut rc = -1;
        let fx = outbox::own_effects(|| {
            // SAFETY: as `frame`; every pointer outlives the call, `hit.damage` and `item` are
            // exclusively borrowed.
            rc = Self::call(self.api.entity_hook, |f| unsafe { f(hook as u32, &mut abi) });
        });
        if let Some(b) = buffer
            && abi.bytes_len <= b.capacity()
        {
            // SAFETY: the managed side wrote `bytes_len` bytes into the buffer's capacity.
            unsafe { b.set_len(abi.bytes_len) };
        }
        let value = (rc == 1 && abi.flag >= 0).then_some(abi.flag == 1);
        HookOut { handled: rc == 1, value, fx, position: abi.position, ints: abi.ints, id: abi.value }
    }

    /// The patched stand-in method of `site` (Harmony prefix → our port via `original` → postfix).
    /// None = the host has no proxy for it, so the caller runs its port itself.
    /// `call.ret` comes back as the patched method's result.
    pub fn routed(&mut self, site: Site, call: &mut Route) -> Option<Effects> {
        let ent = call.ent;
        let rc = call.abi(site, |a| {
            // SAFETY: as `frame`; `a` and its strings outlive the call.
            sites::routing(site, ent, || Self::call(self.api.routed, |f| unsafe { f(a) }))
        });
        let fx = take_effects();
        // < 0: the managed call threw; the port runs its body itself.
        (rc > 0).then_some(fx)
    }

    fn command(&mut self, f: Option<CallFn>, line: &str, who: &Caller, channel: i32) -> Option<Effects> {
        let (rc, fx) = self.command_rc(f, line, who, channel);
        (rc == 1).then_some(fx)
    }

    fn command_rc(&mut self, f: Option<CallFn>, line: &str, who: &Caller, channel: i32) -> (i32, Effects) {
        let call = CommandCall {
            line: Str::of(line),
            user_id: who.user_id,
            user_name: Str::of(who.user_name),
            auth_level: who.auth_level,
            source: who.source,
            channel,
        };
        // SAFETY: as `frame`; `call` outlives it.
        let rc = Self::call(f, |f| unsafe { f(&call) });
        (rc, take_effects())
    }

    fn call<F: Copy>(f: Option<F>, run: impl FnOnce(F) -> i32) -> i32 {
        match f {
            Some(f) => run(f),
            None => -1,
        }
    }
}
