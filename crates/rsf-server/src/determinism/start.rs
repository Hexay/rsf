//! Lockstep's start frame, as tools/tap's RSF_DETERMINISM normalizes vanilla's: the shared
//! stream at `Random.InitState(seed)` and the invoke list in canonical order, each repeating
//! invoke due at `Phase(type/method/where) × repeat` (tools/tap InvokeOrder.cs; vanilla's boot
//! phases are load-order draws). The list itself: `start_list`.

use std::path::Path;

use bevy_ecs::prelude::*;

use super::census;
use crate::rand::shared::Shared;
use crate::sim::SimTime;

/// Ours' frame that is vanilla's start frame, and the frame step.
#[derive(Resource, Debug, Clone, Copy)]
pub struct StartFrame {
    pub frame: u64,
    pub dt: f64,
}

/// A window replay off lockstep (a running server's save, free clock): its frames land on the
/// 1/16 s `FixedUpdate` grid only by chance, so a system whose sends hang on that grid (MLRS
/// realign, a balloon's fuel-off flags) would send at arbitrary moments vanilla never did. A frame
/// on vanilla's recorded frame grid (`clocks::grid`, `SimTime::grid_tt`) reaches vanilla's steps.
pub fn off_fixed_grid(world: &World) -> bool {
    !world.contains_resource::<StartFrame>()
        && world.resource::<SimTime>().grid_tt.is_none()
        && world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save)
}

/// Lockstep's invoke clock: vanilla's `Time.time`, 0 at the start frame; inside a fixed step,
/// its `fixedTime` (`clocks::fixed`).
pub fn time(world: &World) -> f32 {
    if let Some(t) = world.get_resource::<crate::clocks::fixed::FixedSteps>().and_then(|s| s.now) {
        return t;
    }
    frame_time(world)
}

/// `Time.timeAsDouble`: lockstep's frame clock before its float rounding, else the float [`time`]
/// (a fixed step's `fixedTime`; SimTime's nanoseconds aren't vanilla's double, and vectors record
/// the float: passive-gather r2#111560's turret).
pub fn time_as_double(world: &World) -> f64 {
    let fixed = world.get_resource::<crate::clocks::fixed::FixedSteps>().is_some_and(|s| s.now.is_some());
    match world.get_resource::<StartFrame>() {
        Some(s) if !fixed => world.resource::<SimTime>().frame.saturating_sub(s.frame) as f64 * s.dt,
        _ => f64::from(time(world)),
    }
}

/// Vanilla's `Time.time` while the save loads: 0 on a det run (DetClock holds it there until the
/// start frame), else [`time`].
pub fn load_time(world: &World) -> f32 {
    if super::det(world) { 0.0 } else { time(world) }
}

/// [`time`] outside any fixed step: the frame's `Time.time`.
pub fn frame_time(world: &World) -> f32 {
    frame_time_of(world.get_resource::<StartFrame>(), world.resource::<SimTime>())
}

/// [`frame_time`] for a system that holds the resources.
pub fn frame_time_of(start: Option<&StartFrame>, t: &SimTime) -> f32 {
    let Some(s) = start else { return t.grid_tt.unwrap_or_else(|| t.seconds()) };
    (t.frame.saturating_sub(s.frame) as f64 * s.dt) as f32
}

/// tools/tap DetClock.FrameBase: lockstep's `Time.frameCount` at the start frame.
pub(crate) const FRAME_BASE: u64 = 1 << 24;

/// `Time.frameCount` where its value (not just its changes) is read: lockstep's is
/// DetClock's `FrameBase` + frames since the start frame.
pub fn frame_count(world: &World) -> u64 {
    let frame = world.resource::<SimTime>().frame;
    world.get_resource::<StartFrame>().map_or(frame, |s| FRAME_BASE + frame.saturating_sub(s.frame))
}

/// This step's `Time.deltaTime`: 0 on lockstep's start frame, as vanilla's (det.jsonl `f` 0).
pub fn delta(world: &World) -> f32 {
    let delta = world.resource::<SimTime>().delta;
    match world.get_resource::<StartFrame>() {
        Some(s) if world.resource::<SimTime>().frame == s.frame => 0.0,
        _ => delta,
    }
}

/// After boot: the next step is vanilla's start frame.
pub fn install(world: &mut World, dt: f64, c: &super::DetermConvars) {
    if super::det(world) {
        crate::persist::boot_cache::build(world);
    }
    let frame = world.resource::<SimTime>().frame + 1;
    let seed = c.seed.unwrap_or(1);
    let draws = load_or_off("rsf.detfill", c.fill.as_deref(), census::load).unwrap_or_default();
    if let Some(feed) = load_or_off("rsf.detinput", c.input.as_deref(), super::input::load) {
        world.insert_resource(feed);
    }
    tracing::info!("lockstep: start frame {frame}, seed {seed}, {} census draws to fill from", draws.len());
    world.insert_resource(StartFrame { frame, dt });
    if let Some(fc) = load_or_off("rsf.fillcheck", c.fillcheck.as_deref(), crate::populate::fillcheck::load) {
        world.insert_resource(fc);
    }
    if let Some(p) = &c.invokes {
        super::invoke_dump::open(world, p, c.invokes_all).unwrap_or_else(|e| tracing::error!("{e}"));
    }
    crate::animal::brain::hazards::boot_tick(world);
    // vanilla's in-frame run order of the invokes ours has (det-invokes.txt beside the census)
    let order = c.fill.as_deref().and_then(census::invoke_order);
    if boots_fresh(world) {
        // the whole boot draws before the start frame's reseed, as on a free clock
        if let Some(o) = order {
            world.insert_resource(o);
        }
        boot_world(world, true);
        world.insert_resource(Shared::new(seed, frame, draws));
    } else {
        // the piles' Awake draws are load-time: before the shared stream, and before tick::install
        crate::spawn_group::junk::install(world);
        crate::privilege::decay_load::install(world);
        world.insert_resource(Shared::new(seed, frame, draws));
        if let Some(o) = order {
            world.insert_resource(o);
        }
        install_start_invokes(world);
        crate::spawn_group::junk_water::boot(world);
        crate::spawn_group::tick::install(world);
    }
    super::det_ids::reseed(world, seed);
    if let Some(uid) = load_or_off("rsf.detids", c.ids.as_deref(), start_uid) {
        continue_ids_after(world, uid);
    }
    let frac = load_or_off("rsf.detfill todfrac", c.fill.as_deref(), start_tod_fraction);
    if let (Some(f), Some(mut tod)) = (frac, world.get_resource_mut::<crate::metabolism::tod::TodClock>()) {
        tracing::info!("lockstep: TOD timeFraction {f} (vanilla's at its start frame)");
        tod.fraction = f;
        tod.phased = true;
    }
    // boot pins end at the start frame's InitState (tools/replay det/boot.rs), which vanilla's
    // start-frame ServerMgr.Update runs after its work queues (det-ai-short: 20 loaded Gen2 animals'
    // first OnStateEnter). A call ours' boot left unmade is only those queues' (PuzzleReset.Start's
    // ResetTimer: ours' reset ticks come from the start list)
    if world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.boot)
        && let Some(mut d) = world.get_resource_mut::<crate::rand::Draws>()
    {
        d.start_pass = std::mem::take(&mut d.sites);
    }
}

fn recorded(pins: &crate::gather::pins::SpawnPins) -> bool {
    pins.pins_world() || pins.live_save
}

/// Whether the world's spawns, eggs and slow ticks come from a recording's pins.
pub fn is_recorded(world: &World) -> bool {
    world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(recorded)
}

/// Whether a start list follows the save's load, so the invokes it registers are held for it (a loaded cow's `PersistentTimer.Fire`).
pub fn holds_load(c: &super::DetermConvars, pins: &crate::gather::pins::SpawnPins) -> bool {
    c.lockstep > 0.0 || (c.start_follows && !recorded(pins))
}

/// A free-clock server: a fresh world's map entities, vanilla's boot invokes, junk piles and spawn-group tick as [`install`]
/// has them, minus its seeded stream, census and start frame. A recorded world's (`rsf.pins`)
/// spawns come from its pins instead.
pub fn install_free(world: &mut World) {
    if is_recorded(world) {
        return;
    }
    boot_world(world, fresh_world(world));
    // TODO(exact): a live server saves without `_SaveCache`; what is unproven: out/handover/port-unnamed.md § Save cache
    if crate::persist::boot_cache::is_live(world) && world.resource::<crate::ServerConfig>().save_check.is_some() {
        crate::persist::boot_cache::build(world);
    }
}

/// ServerMgr's boot after the load: on a fresh world SpawnMapEntities and InitialSpawn's
/// populations first; the junk piles, boot invokes and spawn-group tick; then the groups'
/// InitialSpawn and CreateImportantEntities on a fresh world.
fn boot_world(world: &mut World, fresh: bool) {
    if fresh {
        super::boot_queue::open(world);
        crate::entity::map_spawn::spawn_fresh(world);
        crate::populate::initial_fill(world);
        crate::animal::brain::boot_pose::snap_fresh(world);
    }
    crate::spawn_group::junk::install(world);
    install_start_invokes(world);
    crate::spawn_group::junk_water::boot(world);
    crate::spawn_group::tick::install(world);
    if fresh {
        crate::spawn_group::tick::initial_spawn(world);
        super::important::create_important_entities(world);
        crate::clans::invoke_handle_events(world);
        super::boot_queue::phase_queued_repeats(world);
        crate::entity::invoke_fixed::phase_queued(world);
    } else {
        super::important::create_missing_on_load(world);
    }
}

fn fresh_world(world: &World) -> bool {
    !world.get_resource::<crate::persist::Persist>().is_some_and(|p| p.loaded)
}

/// A fresh, unrecorded world: its boot spawns come from `install`/[`install_free`], not `Sim::new`.
pub fn boots_fresh(world: &World) -> bool {
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>();
    fresh_world(world) && !pins.is_some_and(recorded)
}

/// `TOD_Time.timeFraction` at the det run's start (det.jsonl start record `todfrac`, f32 bits).
fn start_tod_fraction(dir: &Path) -> Result<f32, String> {
    let text = std::fs::read_to_string(dir.join("det.jsonl")).map_err(|e| e.to_string())?;
    text.lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .find(|v| v.get("start").is_some())
        .and_then(|v| v.get("todfrac")?.as_u64())
        .map(|b| f32::from_bits(b as u32))
        .filter(|f| f.is_finite())
        .ok_or_else(|| "no start-record todfrac (a det run before it was recorded)".into())
}

/// Ours' next net id follows vanilla's last at the det run's start (`dir`'s det.jsonl).
pub fn pin_start_uid(world: &mut World, dir: &Path) {
    if let Some(uid) = load_or_off("det start uid", Some(dir), start_uid) {
        continue_ids_after(world, uid);
    }
}

fn continue_ids_after(world: &mut World, uid: u64) {
    let mut ids = world.resource_mut::<crate::entity::NetIds>();
    tracing::info!("lockstep: net ids continue after vanilla's {uid} (ours {})", ids.last());
    ids.take_next_as(uid + 1);
}

/// The start list as the `InvokeHandler`, which then owns the loaded entities' invokes ours
/// queued on its own timers at boot (fuse decay, NPC vending installs).
pub fn install_start_invokes(world: &mut World) {
    crate::vehicle::engine::train_signal::set_up_boot(world);
    let h = super::start_list::start_invokes(world);
    world.insert_resource(h);
    crate::entity::invoke_fixed::install_start(world);
    crate::io::fuse::hand_decay_to_lockstep(world);
    crate::deployable::display::hand_install_to_lockstep(world);
    crate::deep_sea::hand_tick_to_lockstep(world);
}

/// The det run's last uid given at its start frame (det.jsonl `f` 0).
fn start_uid(dir: &Path) -> Result<u64, String> {
    let text = std::fs::read_to_string(dir.join("det.jsonl")).map_err(|e| e.to_string())?;
    text.lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .find(|v| v.get("f").and_then(serde_json::Value::as_u64) == Some(0))
        .and_then(|v| v.get("uid")?.as_u64())
        .ok_or_else(|| "no start-frame uid (a det run before uids were recorded)".into())
}

fn load_or_off<T>(name: &str, path: Option<&Path>, load: impl FnOnce(&Path) -> Result<T, String>) -> Option<T> {
    load(path?).map_err(|e| tracing::error!("{name} off: {e}")).ok()
}

pub(crate) use super::place::{place, place_bits};

/// tools/tap InvokeOrder.Phase: FNV-1a over the key's UTF-16 units, over 2³².
pub fn phase(key: &str) -> f32 {
    let h = key.encode_utf16().fold(2_166_136_261u32, |h, c| (h ^ u32::from(c)).wrapping_mul(16_777_619));
    h as f32 / 4_294_967_296.0
}
