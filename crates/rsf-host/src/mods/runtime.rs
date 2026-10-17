//! wasmtime host for mods built against `wit/rsf-mod.wit`. One store per mod; a mod that traps
//! or overruns its epoch budget is marked faulted and skipped until reloaded.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use wasmtime::component::{Component, HasSelf, Linker, ResourceTable};
use wasmtime::{Config, Engine, Store};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

use crate::commands::{Command, CommandBuffer};

wasmtime::component::bindgen!({ world: "rsf-mod", path: "../../wit" });

// The world's `use types.{...}` puts those aliases at this module's root.
use rsf::mods::types::Vec3;

/// Hook bits as returned by `rsf_mods_hooks`; mirrored in `bridge/src/Hooks.cs`.
pub const HOOK_PLAYER_CONNECTED: u32 = 1 << 0;
pub const HOOK_ENTITY_SPAWNED: u32 = 1 << 1;
pub const HOOK_ENTITY_TAKE_DAMAGE: u32 = 1 << 2;

fn hook_bit(hook: Hook) -> u32 {
    match hook {
        Hook::PlayerConnected => HOOK_PLAYER_CONNECTED,
        Hook::EntitySpawned => HOOK_ENTITY_SPAWNED,
        Hook::EntityTakeDamage => HOOK_ENTITY_TAKE_DAMAGE,
    }
}

const EPOCH_TICK: Duration = Duration::from_millis(1);
/// Per-hook-call budget in epoch ticks (~1 ms each).
const HOOK_BUDGET_TICKS: u64 = 10;

pub struct ModState {
    wasi: WasiCtx,
    table: ResourceTable,
    pending: Vec<Command>,
}

impl WasiView for ModState {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView { ctx: &mut self.wasi, table: &mut self.table }
    }
}

impl rsf::mods::types::Host for ModState {}

impl rsf::mods::server::Host for ModState {
    fn chat_to(&mut self, player: u64, text: String) {
        self.pending.push(Command::ChatTo { player, text });
    }
    fn broadcast(&mut self, text: String) {
        self.pending.push(Command::Broadcast { text });
    }
    fn spawn_entity(&mut self, prefab: String, pos: Vec3) {
        self.pending.push(Command::SpawnEntity { prefab, pos: [pos.x, pos.y, pos.z] });
    }
    fn log(&mut self, msg: String) {
        self.pending.push(Command::Log { msg });
    }
}

struct LoadedMod {
    store: Store<ModState>,
    bindings: RsfMod,
    hooks: u32,
    fault: Option<String>,
}

/// Combined result of `on-entity-take-damage` across mods.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DamageOutcome {
    pub cancelled: bool,
    pub scale: f32,
}

pub struct ModRuntime {
    engine: Engine,
    linker: Linker<ModState>,
    mods: Vec<LoadedMod>,
    commands: CommandBuffer,
    ticker_stop: Arc<AtomicBool>,
    ticker: Option<JoinHandle<()>>,
}

impl ModRuntime {
    pub fn new() -> wasmtime::Result<Self> {
        let mut config = Config::new();
        config.epoch_interruption(true);
        let engine = Engine::new(&config)?;

        let mut linker = Linker::new(&engine);
        wasmtime_wasi::p2::add_to_linker_sync(&mut linker)?;
        RsfMod::add_to_linker::<_, HasSelf<_>>(&mut linker, |state| state)?;

        let ticker_stop = Arc::new(AtomicBool::new(false));
        let ticker = {
            let engine = engine.clone();
            let stop = Arc::clone(&ticker_stop);
            std::thread::Builder::new().name("rsf-epoch".into()).spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    std::thread::sleep(EPOCH_TICK);
                    engine.increment_epoch();
                }
            })?
        };

        Ok(Self { engine, linker, mods: Vec::new(), commands: CommandBuffer::default(), ticker_stop, ticker: Some(ticker) })
    }

    /// Compiles and instantiates a component; returns its slot index.
    pub fn load(&mut self, path: &Path) -> wasmtime::Result<usize> {
        let component = Component::from_file(&self.engine, path)?;
        // No preopens, env, args or network: a mod reaches the server only through `server`.
        let state = ModState { wasi: WasiCtx::builder().inherit_stderr().build(), table: ResourceTable::new(), pending: Vec::new() };
        let mut store = Store::new(&self.engine, state);
        store.set_epoch_deadline(HOOK_BUDGET_TICKS);
        store.epoch_deadline_trap();
        let bindings = RsfMod::instantiate(&mut store, &component, &self.linker)?;
        let hooks = bindings.call_hooks(&mut store)?.into_iter().fold(0, |mask, h| mask | hook_bit(h));
        self.mods.push(LoadedMod { store, bindings, hooks, fault: None });
        Ok(self.mods.len() - 1)
    }

    /// Union of hooks wanted by healthy mods; the bridge patches exactly these.
    pub fn subscribed_hooks(&self) -> u32 {
        self.mods.iter().filter(|m| m.fault.is_none()).fold(0, |mask, m| mask | m.hooks)
    }

    pub fn unload_all(&mut self) {
        self.mods.clear();
        self.commands.clear();
    }

    pub fn mod_count(&self) -> usize {
        self.mods.len()
    }

    pub fn fault(&self, index: usize) -> Option<&str> {
        self.mods.get(index).and_then(|m| m.fault.as_deref())
    }

    pub fn on_player_connected(&mut self, player: &Player) {
        self.dispatch(HOOK_PLAYER_CONNECTED, |m| m.bindings.call_on_player_connected(&mut m.store, player));
    }

    pub fn on_entity_spawned(&mut self, entity: &Entity) {
        self.dispatch(HOOK_ENTITY_SPAWNED, |m| m.bindings.call_on_entity_spawned(&mut m.store, entity));
    }

    pub fn on_entity_take_damage(&mut self, damage: &Damage) -> DamageOutcome {
        let mut outcome = DamageOutcome { cancelled: false, scale: 1.0 };
        self.dispatch(HOOK_ENTITY_TAKE_DAMAGE, |m| {
            if outcome.cancelled {
                return Ok(());
            }
            match m.bindings.call_on_entity_take_damage(&mut m.store, *damage)? {
                DamageResult::Pass => {}
                DamageResult::Cancel => outcome.cancelled = true,
                DamageResult::Scale(factor) => outcome.scale *= factor,
            }
            Ok(())
        });
        outcome
    }

    pub fn commands(&self) -> &CommandBuffer {
        &self.commands
    }

    pub fn clear_commands(&mut self) {
        self.commands.clear();
    }

    /// Runs `call` on every healthy mod, then moves its queued commands into the shared buffer.
    /// A failed call faults the mod: a component instance that trapped cannot be re-entered.
    fn dispatch(&mut self, hook: u32, mut call: impl FnMut(&mut LoadedMod) -> wasmtime::Result<()>) {
        for m in self.mods.iter_mut().filter(|m| m.fault.is_none() && m.hooks & hook != 0) {
            m.store.set_epoch_deadline(HOOK_BUDGET_TICKS);
            if let Err(err) = call(m) {
                // The top-level message is a generic "error while executing"; the trap kind is the root cause.
                m.fault = Some(err.root_cause().to_string());
            }
            for command in m.store.data_mut().pending.drain(..) {
                self.commands.push(command);
            }
        }
    }
}

impl Drop for ModRuntime {
    fn drop(&mut self) {
        self.ticker_stop.store(true, Ordering::Relaxed);
        if let Some(ticker) = self.ticker.take() {
            let _ = ticker.join();
        }
    }
}
