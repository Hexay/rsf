//! Lockstep's start frame, as tools/tap's RSF_DETERMINISM normalizes vanilla's: the shared
//! stream at `Random.InitState(seed)` and the invoke list in canonical order, each repeating
//! invoke due at `Phase(type/method/where) × repeat` (tools/tap InvokeOrder.cs; vanilla's boot
//! phases are load-order draws). Invokes ours registers here: [`TABLE`], plus each Buoyancy's
//! sleep check (`item_physics::buoyant`).

use std::path::Path;

use bevy_ecs::prelude::*;

use super::census;
use crate::entity::invoke_handler::{InvokeAction, InvokeHandler, Key};
use crate::entity::Networkable;
use crate::rand::shared::Shared;
use crate::sim::SimTime;
use crate::truth::Prefabs;

/// Repeating randomized invokes vanilla registers at spawn or load, unconditionally:
/// (class or base, `Type.Method`, initial, repeat, random).
const TABLE: &[(&str, &str, f32, f32, f32)] = &[
    ("AutoTurret", "AutoTurret.SendAimDir", 0.0, 0.2, 0.05),
    ("AutoTurret", "AutoTurret.ServerDo", 0.0, 0.03, 0.05),
    ("AutoTurret", "AutoTurret.ServerThink", 0.0, 0.2, 0.0),
    ("JunkPile", "JunkPile.CheckEmpty", 10.0, 30.0, 5.0),
    // InvokeDelay 5 on every RadiationSphere prefab (entities.json)
    ("RadiationSphere", "RadiationSphere.UpdateRadiation", 5.0, 5.0, 0.5),
    ("JunkPileWater", "JunkPileWater.EnqueueNearPlayersCheck", 0.0, 0.75, 0.25),
    ("DiveSiteBuoy", crate::dive_buoy::CHECK, 0.0, 10.0, 5.0),
    ("SimpleShark", crate::animal::shark::CHECK_SLEEP_STATE, 0.0, 1.0, 0.5),
    ("ItemBasedFlowRestrictor", "ItemBasedFlowRestrictor.TickPassthroughItemDecay", 1.0, 1.0, 0.015),
    // InvokeRepeating, every gearbox prefab (destroyPassthroughItemEveryXSeconds 30)
    ("ItemRestrictedWheelSwitch", rsf_io::gearbox::DESTROY_ITEM, 1.0, 1.0, 0.0),
    // ServerTick (every frame) stays io::grid's own
    ("PowergridManager", "PowergridManager.ServerFuseDeteriorationTick", 1.0, 1.0, 0.015),
    ("DeepSeaManager", crate::deep_sea::SERVER_TICK, 5.0, 1.0, 0.0),
    ("NPCVendingMachine", "NPCVendingMachine.HourCheck", 1.0, 15.0, 0.1),
    // PostServerLoad; spawn_group::puzzle resets a generator's puzzle
    ("ElectricGenerator", "ElectricGenerator.ForcePuzzleReset", 4.0, -1.0, 0.0),
    // PostServerLoad (display::lockstep_install skips a BlockOrderRefreshOnLoad machine); Refill
    // is per prefab (boot_invokes)
    ("NPCVendingMachine", "NPCVendingMachine.InstallFromVendingOrders", 1.0, -1.0, 0.0),
    ("ModularCar", "ModularCar.UpdateClients", 0.0, 0.15, 0.02),
    ("ModularCar", "ModularCar.DecayTick", 30.0, 60.0, 6.0),
    ("Bike", "Bike.UpdateClients", 0.0, 0.1, 0.01),
    ("Bike", "Bike.BikeDecay", 30.0, 60.0, 6.0),
    ("RidableHorse", "RidableHorse.UpdateClients", 0.0, 0.333, 0.1),
    ("RidableHorse", "RidableHorse.HorseDecay", 30.0, 60.0, 6.0),
    ("MotorRowboat", "MotorRowboat.BoatDecay", 30.0, 60.0, 6.0),
    ("Kayak", "Kayak.BoatDecay", 30.0, 60.0, 6.0),
    ("Kayak", "Kayak.LowPriorityCheck", 0.0, 5.0, 2.5),
    // a loaded boat's (a fresh one's first run is 7200 s out): vehicle::shore_drift
    ("BaseBoat", "BaseBoat.CheckDriftToShore", 120.0, 120.0, 12.0),
    ("PlayerBoat", "PlayerBoat.CheckForPlayersAboard", 0.0, 2.0, 0.2),
    ("PlayerBoat", "PlayerBoat.BoatDecay", 30.0, 60.0, 6.0),
    ("HotAirBalloon", "HotAirBalloon.UpdateIsGrounded", 0.0, 3.0, 0.2),
    ("HotAirBalloon", "HotAirBalloon.DecayTick", 30.0, 60.0, 6.0),
    // NPCPlayer.ServerInit: PositionTickRate 0.1, random = 0.1f * 0.1f rounded from double
    ("NPCPlayer", "NPCPlayer.TickMovement", 1.0, 0.1, f32::from_bits(0x3c23_d70b)),
    // loaded asleep (NPCShopKeeper.DelayedSleepEnd pending): RunOfflineMetabolism(true)
    ("NPCPlayer", "BasePlayer.OfflineMetabolism", 1.0, 1.0, 0.1),
    ("NPCShopKeeper", "NPCShopKeeper.DelayedSleepEnd", 3.0, -1.0, 0.0),
    // ServerInit when CanDecay (every placed blocker prefab); cadence only: the grace timer runs
    // on vanilla's recorded ticks (clocks::queues::decay_tick)
    ("MonumentBlocker", "MonumentBlocker.DecayTick", 60.0, 60.0, 0.0),
    // ClanManager.Initialize, only with clans on (a fresh world's: clans::invoke_handle_events)
    ("ClanManager", crate::clans::HANDLE_EVENTS, 1.0, 0.25, 0.1),
];

/// Ours' frame that is vanilla's start frame, and the frame step.
#[derive(Resource, Debug, Clone, Copy)]
pub struct StartFrame {
    pub frame: u64,
    pub dt: f64,
}

/// A window replay off lockstep (a running server's save, free clock): its frames land on the
/// 1/16 s `FixedUpdate` grid only by chance, so a system whose sends hang on that grid (MLRS
/// realign, a balloon's fuel-off flags) would send at arbitrary moments vanilla never did.
pub fn off_fixed_grid(world: &World) -> bool {
    !world.contains_resource::<StartFrame>() && world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save)
}

/// Lockstep's invoke clock: vanilla's `Time.time`, 0 at the start frame; inside a fixed step,
/// its `fixedTime` (`clocks::fixed`).
pub fn time(world: &World) -> f32 {
    if let Some(t) = world.get_resource::<crate::clocks::fixed::FixedSteps>().and_then(|s| s.now) {
        return t;
    }
    frame_time(world)
}

/// Vanilla's `Time.time` while the save loads: 0 on a det run (DetClock holds it there until the
/// start frame), else [`time`].
pub fn load_time(world: &World) -> f32 {
    if super::det(world) { 0.0 } else { time(world) }
}

/// [`time`] outside any fixed step: the frame's `Time.time`.
pub fn frame_time(world: &World) -> f32 {
    let Some(s) = world.get_resource::<StartFrame>() else { return world.resource::<SimTime>().seconds() };
    let k = world.resource::<SimTime>().frame.saturating_sub(s.frame);
    (k as f64 * s.dt) as f32
}

/// tools/tap DetClock.FrameBase: lockstep's `Time.frameCount` at the start frame.
const FRAME_BASE: u64 = 1 << 24;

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
    crate::persist::boot_cache::build(world);
    let frame = world.resource::<SimTime>().frame + 1;
    let seed = c.seed.unwrap_or(1);
    let draws = load_or_off("rsf.detfill", c.fill.as_deref(), census::load).unwrap_or_default();
    if let Some(feed) = load_or_off("rsf.detinput", c.input.as_deref(), super::input::load) {
        world.insert_resource(feed);
    }
    tracing::info!("lockstep: start frame {frame}, seed {seed}, {} census draws to fill from", draws.len());
    world.insert_resource(StartFrame { frame, dt });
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
}

/// A free-clock server: a fresh world's map entities, vanilla's boot invokes, junk piles and spawn-group tick as [`install`]
/// has them, minus its seeded stream, census and start frame. A recorded world's (`rsf.pins`)
/// spawns come from its pins instead.
pub fn install_free(world: &mut World) {
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>();
    if pins.is_some_and(|p| p.pins_world() || p.live_save) {
        return;
    }
    boot_world(world, fresh_world(world));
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
    }
}

fn fresh_world(world: &World) -> bool {
    !world.get_resource::<crate::persist::Persist>().is_some_and(|p| p.loaded)
}

/// A fresh, unrecorded world: its boot spawns come from `install`/[`install_free`], not `Sim::new`.
pub fn boots_fresh(world: &World) -> bool {
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>();
    fresh_world(world) && !pins.is_some_and(|p| p.pins_world() || p.live_save)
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
    let h = start_invokes(world);
    world.insert_resource(h);
    crate::entity::invoke_fixed::install_start(world);
    crate::io::fuse::hand_decay_to_lockstep(world);
    crate::deployable::display::hand_install_to_lockstep(world);
    crate::deep_sea::hand_tick_to_lockstep(world);
}

/// The start frame's invoke list: [`TABLE`]'s and the spawn groups' / puzzle tickers', in
/// canonical order, each at its start due.
fn start_invokes(world: &mut World) -> InvokeHandler {
    crate::truth::bones::get(world);
    let mut list = boot_invokes(world);
    let held = super::boot_queue::take(world, &list);
    list.extend(held);
    list.extend(crate::entity::invoke_lockstep::take_start_rows(world));
    for (type_name, method, place, a) in crate::spawn_group::boot_invokes(world) {
        let site = format!("{type_name}/{method}/{place}");
        list.push((format!("{site}/{:020}", a.id), site, a));
    }
    list.sort_by(|a, b| a.0.cmp(&b.0));
    let mut h = InvokeHandler::default();
    for (_, site, a) in list {
        // one-shots keep their due: registered at time 0 by the start frame's load
        let due = if a.repeat > 0.0 { phase(&site) * a.repeat } else { a.initial };
        tracing::debug!(target: "lockstep", "start invoke {} {due} {site} {}", a.key.method, a.id);
        h.insert(a, due);
    }
    h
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

#[crate::probe::hit]
/// port: BaseEntity.ToggleNetworkPositionTick — `InvokeRandomized(NetworkPositionTick, rate,
/// rate - rate * 0.05, rate * 0.05)`, each argument rounded once from double (Mono).
pub fn position_tick(rate: f32) -> (&'static str, f32, f32, f32) {
    let r = f64::from(rate);
    let k = f64::from(0.05f32);
    ("BaseEntity.NetworkPositionTick", rate, (r - r * k) as f32, (r * k) as f32)
}

fn load_or_off<T>(name: &str, path: Option<&Path>, load: impl FnOnce(&Path) -> Result<T, String>) -> Option<T> {
    load(path?).map_err(|e| tracing::error!("{name} off: {e}")).ok()
}

/// TABLE's invokes for every networked entity: (canonical sort key, phase key, action).
fn boot_invokes(world: &mut World) -> Vec<(String, String, InvokeAction)> {
    let fresh = boots_fresh(world);
    let clans = world.contains_resource::<crate::clans::Clans>();
    let mut q = world.query::<(Entity, &Networkable, Has<crate::persist::save_list::Unsaved>)>();
    let world: &World = world;
    let prefabs = world.resource::<Prefabs>();
    let mut out = Vec::new();
    for (e, net, unsaved) in q.iter(world) {
        let (Some(info), Some(place)) = (prefabs.get(net.prefab_id), super::place::entity_place(world, e)) else { continue };
        let tick = info.position_tick.filter(|&(rate, fixed)| rate >= 0.0 && !fixed).map(|(rate, _)| position_tick(rate));
        // NPCVendingMachine.ServerInit: InvokeRandomized(Refill, 1, RefillTime, 0.1), per prefab
        let refill = crate::deployable::display::refill_time(world, net.prefab_id).map(|t| ("NPCVendingMachine.Refill", 1.0, t, 0.1));
        // ElectricGenerator.ServerInit queues ForcePuzzleReset only when !enableSaving; PostServerLoad (a load) always.
        // OfflineMetabolism is StartSleeping's: only a load starts an NPC asleep
        let skip = |m: &str| {
            (fresh && ((!unsaved && m == "ElectricGenerator.ForcePuzzleReset") || m == "BasePlayer.OfflineMetabolism"))
                || (m == crate::clans::HANDLE_EVENTS && !clans)
        };
        let rows = TABLE.iter().filter(|r| info.is(r.0) && !skip(r.1)).map(|r| (r.1, r.2, r.3, r.4));
        let signal = crate::vehicle::engine::train_signal::start_invoke(world, e);
        let (i, r, v) = crate::item_physics::buoyant::CHECK_SLEEP_TIMING;
        let sleep = crate::item_physics::buoyant::placed_buoyancy(world, e).then_some((crate::item_physics::buoyant::CHECK_SLEEP, i, r, v));
        for (method, initial, repeat, random) in rows.chain(tick).chain(refill).chain(signal).chain(sleep) {
            let site = format!("{}/{method}/{place}", super::place::sender_type(&info.type_name, method));
            let key = format!("{site}/{:020}", net.id.0);
            let a = InvokeAction { key: Key::named(e, method), id: net.id.0, initial, repeat, random };
            out.push((key, site, a));
        }
    }
    out
}

pub(crate) use super::place::place;

/// tools/tap InvokeOrder.Phase: FNV-1a over the key's UTF-16 units, over 2³².
pub fn phase(key: &str) -> f32 {
    let h = key.encode_utf16().fold(2_166_136_261u32, |h, c| (h ^ u32::from(c)).wrapping_mul(16_777_619));
    h as f32 / 4_294_967_296.0
}
