//! Lockstep's start-frame invoke list (`start::install_start_invokes`): [`TABLE`]'s per-class
//! invokes, each Buoyancy's sleep check (`item_physics::buoyant`), the spawn groups' / puzzle
//! tickers' and held boot rows, in canonical order, each
//! repeating one due at `Phase(type/method/place) × repeat` (tools/tap InvokeOrder.cs).

use bevy_ecs::prelude::*;

use super::start::{boots_fresh, phase};
use crate::entity::invoke_handler::{InvokeAction, InvokeHandler, Key};
use crate::entity::Networkable;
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
    // InvokeRepeating(ServerTick, 0, 0): a NaN due, run every frame (io::grid::late_update stands down)
    ("PowergridManager", crate::io::grid::SERVER_TICK, f32::NAN, 0.0, 0.0),
    ("PowergridManager", "PowergridManager.ServerFuseDeteriorationTick", 1.0, 1.0, 0.015),
    // ServerInit with contacts on; lockstep only (else notify::contacts::frame runs them)
    ("RelationshipManager", crate::notify::contacts::UPDATE_REPUTATIONS, 0.0, 0.05, 0.0),
    ("RelationshipManager", crate::notify::contacts::SEND_RELATIONSHIPS, 0.0, 5.0, 0.0),
    ("DeepSeaManager", crate::deep_sea::SERVER_TICK, 5.0, 1.0, 0.0),
    ("NPCVendingMachine", "NPCVendingMachine.HourCheck", 1.0, 15.0, 0.1),
    ("Marketplace", "Marketplace.ServerChargeTick", 1.0, 1.0, 0.1),
    ("DeliveryDrone", "DeliveryDrone.Think", 0.0, 0.5, 0.25),
    // PostServerLoad; spawn_group::puzzle resets a generator's puzzle
    ("ElectricGenerator", "ElectricGenerator.ForcePuzzleReset", 4.0, -1.0, 0.0),
    // PostServerLoad (display::lockstep_install skips a BlockOrderRefreshOnLoad machine); Refill
    // is per prefab (boot_invokes)
    ("NPCVendingMachine", "NPCVendingMachine.InstallFromVendingOrders", 1.0, -1.0, 0.0),
    ("ModularCar", "ModularCar.UpdateClients", 0.0, 0.15, 0.02),
    ("ModularCar", "ModularCar.DecayTick", 30.0, 60.0, 6.0),
    ("Bike", "Bike.UpdateClients", 0.0, 0.1, 0.01),
    ("Bike", "Bike.BikeDecay", 30.0, 60.0, 6.0),
    ("PlayerHelicopter", crate::vehicle::decay::HELI, 30.0, 60.0, 6.0),
    ("BaseSubmarine", crate::vehicle::decay::SUB, 30.0, 60.0, 6.0),
    ("DiverPropulsionVehicle", crate::vehicle::dpv::UPDATE, 0.0, 0.15, 0.02),
    ("DiverPropulsionVehicle", crate::vehicle::decay::DPV, 30.0, 60.0, 6.0),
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
    // ServerInit when CanDecay (every placed blocker prefab)
    ("MonumentBlocker", crate::monument_blocker::DECAY_TICK, 60.0, 60.0, 0.0),
    // EggDropFrequency 30 on both prefabs; the tutorial's lays nothing
    ("Chicken", crate::animal::chicken::QUEUE_CHECK, 30.0, 30.0, 15.0),
    // ClanManager.Initialize, only with clans on (a fresh world's: clans::invoke_handle_events)
    ("ClanManager", crate::clans::HANDLE_EVENTS, 1.0, 0.25, 0.1),
    // ServerInit's Invoke(RefreshVineState, 0.25), re-armed while Application.isLoading
    ("VineSwingingTree", "VineSwingingTree.RefreshVineState", 0.25, -1.0, 0.0),
    // ServerInit's Invoke(KillMe, 60 * DurationMinutes): overgrazedarea's 30; runs as invoke_lockstep::kill
    ("DepletedArea", crate::entity::invoke_lockstep::kill::DEPLETED_AREA, 1800.0, -1.0, 0.0),
];

/// The start frame's invoke list: [`TABLE`]'s, the keepers' Greetings, and the spawn groups' /
/// puzzle tickers', in canonical order, each at its start due.
pub fn start_invokes(world: &mut World) -> InvokeHandler {
    crate::truth::bones::get(world);
    let mut list = boot_invokes(world);
    list.extend(crate::npc::shopkeeper::greeting_rows(world));
    let held = super::boot_queue::take(world, &list);
    list.extend(held);
    list.extend(crate::entity::invoke_lockstep::take_start_rows(world));
    for (type_name, method, place, a) in crate::spawn_group::boot_invokes(world) {
        let site = format!("{type_name}/{method}/{place}");
        list.push((format!("{site}/{:020}", a.id), site, a));
    }
    list.extend(mission_point_rows(world));
    list.extend(blackboard_rows(world));
    list.extend(crate::events::schedule::start_rows(world));
    list.extend(crate::metabolism::rain_grace::start_row(world));
    list.push(ai_navmesh_row(world));
    list.extend(crate::npc::brain::wake_trigger::start_rows(world));
    list.sort_by(|a, b| a.0.cmp(&b.0));
    super::invoke_dump::note_sites(world, list.iter().map(|r| (r.2.key, r.1.as_str())));
    let mut h = InvokeHandler::default();
    let mut keys = std::collections::HashMap::new();
    for (key, site, a) in list {
        // one-shots keep their due: registered at time 0 by the start frame's load. The phase is
        // the sort key's (an InvokeHandler-sent row labels its target type in `site`)
        let due = if a.repeat > 0.0 { phase(key.rsplit_once('/').map_or(&site, |k| k.0)) * a.repeat } else { a.initial };
        tracing::debug!(target: "lockstep", "start invoke {} {due} {site} {}", a.key.method, a.id);
        h.insert(a, due);
        keys.insert(a.key, key);
    }
    h.start_keys = Some(keys);
    h
}

/// tools/tap InvokeOrder.Prefix's: the start frame's first DoTick sorts the whole list, so
/// the rows queued after the start list was built (a loaded animal's first `RootMotionPlayer.PlayServer`
/// in the start frame's Update) take their canonical place, not the tail; a late repeat (finite
/// due) is phased as the start rows. Once.
pub fn normalize(world: &mut World, now: f32) {
    let Some(mut keys) = world.get_resource_mut::<InvokeHandler>().and_then(|mut h| h.start_keys.take()) else { return };
    let h = world.resource::<InvokeHandler>();
    let late: Vec<_> = h.listed_actions().iter().filter(|a| !keys.contains_key(&a.key)).copied().collect();
    let mut phased = Vec::new();
    for a in late {
        // TODO(exact): a late row ours can't place keeps the tail
        let Some((key, site, _)) = super::boot_queue::row(world, a) else { continue };
        if a.repeat > 0.0 && world.resource::<InvokeHandler>().due_of(a.key).is_some_and(|d| !d.is_nan()) {
            phased.push((a.key, now + phase(&site) * a.repeat));
        }
        keys.insert(a.key, key);
    }
    let h = world.resource::<InvokeHandler>();
    let mut order: Vec<usize> = (0..h.len()).collect();
    let at = |i: usize| keys.get(&h.listed_actions()[i].key);
    order.sort_by(|&x, &y| match (at(x), at(y)) {
        (Some(a), Some(b)) => a.cmp(b),
        (a, b) => b.is_some().cmp(&a.is_some()),
    });
    let mut h = world.resource_mut::<InvokeHandler>();
    h.reorder(&order);
    for (k, due) in phased {
        h.set_due(k, due);
    }
}

/// `MissionPoint.DropToGround`, one per scene point with `dropToGround` (truth
/// `missionpoints.<size>.<seed>.json`): boot loads, so each one's retry is pending. The sender is
/// vanilla's `InvokeHandler` itself, so the rows sort as its; InvokeLog names the target, `MissionPoint`.
/// Ours' sender is a bare entity per point (one action each).
fn mission_point_rows(world: &mut World) -> Vec<super::boot_queue::Row> {
    const METHOD: &str = "MissionPoint.DropToGround";
    const SORT: &str = "InvokeHandler/MissionPoint.DropToGround//InvokeHandler@00000000,00000000,00000000";
    const SITE: &str = "MissionPoint/MissionPoint.DropToGround//InvokeHandler@00000000,00000000,00000000";
    let Some((size, seed)) = world.get_resource::<crate::world::WorldInfo>().map(|w| (w.size, w.seed)) else { return Vec::new() };
    let path = world.resource::<crate::config::ServerConfig>().truth.join(format!("missionpoints.{size}.{seed}.json"));
    // TODO(exact): per_world::require once every dumped world has the file
    let Some(v) = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok()) else { return Vec::new() };
    // only scene points: an entity's (DiveSite's, spawned after load) drop once, 0.5 s after its Start, before the window
    let scene = |p: &serde_json::Value| p["owner"].as_str() == Some("");
    let points = v["missionPoints"].as_array().map_or(0, |a| a.iter().filter(|p| p["dropToGround"].as_bool() == Some(true) && scene(p)).count());
    (0..points)
        .map(|_| {
            let e = world.spawn_empty().id();
            (format!("{SORT}/{:020}", 0), SITE.to_owned(), InvokeAction { key: Key::named(e, METHOD), id: 0, initial: 0.5, repeat: -1.0, random: 0.0 })
        })
        .collect()
}

/// port: Rust.Ai.Gen2.BlackboardComponent.InitShared — `InvokeHandler.Instance.InvokeRepeating(CleanExpiredFacts,
/// Random.value, 1)`, one per entity with the component. Sent by vanilla's `InvokeHandler`, as
/// [`mission_point_rows`]; ours' sender is the entity, so the invoke reaches its brain.
// TODO(exact): the rows tie on key and due; ours' order among them is the query's, vanilla's its InitShared order
#[crate::probe::hit]
fn blackboard_rows(world: &mut World) -> Vec<super::boot_queue::Row> {
    use crate::animal::brain::CLEAN_EXPIRED_FACTS as METHOD;
    const SORT: &str = "InvokeHandler/BlackboardComponent.CleanExpiredFacts//InvokeHandler@00000000,00000000,00000000";
    const SITE: &str = "BlackboardComponent/BlackboardComponent.CleanExpiredFacts//InvokeHandler@00000000,00000000,00000000";
    let mut q = world.query_filtered::<Entity, With<Networkable>>();
    let world: &World = world;
    let has = |e: Entity| crate::entity::components_port::components(world, e).iter().any(|c| c.type_name == "BlackboardComponent");
    q.iter(world)
        .filter(|&e| has(e))
        .map(|e| (format!("{SORT}/{:020}", 0), SITE.to_owned(), InvokeAction { key: Key::named(e, METHOD), id: 0, initial: 0.0, repeat: 1.0, random: 0.0 }))
        .collect()
}

/// `DynamicNavMesh.OnEnable`'s `InvokeRepeating(FinishBuildingNavmesh, 0, 1)` on the world's
/// ai.prefab: cadence only (its body lands a Unity navmesh build; no draws), it holds its slot.
fn ai_navmesh_row(world: &mut World) -> super::boot_queue::Row {
    const METHOD: &str = "DynamicNavMesh.FinishBuildingNavmesh";
    const SITE: &str = "DynamicNavMesh/DynamicNavMesh.FinishBuildingNavmesh//assets/bundled/prefabs/world/ai.prefab@00000000,00000000,00000000";
    let e = world.spawn_empty().id();
    (format!("{SITE}/{:020}", 0), SITE.to_owned(), InvokeAction { key: Key::named(e, METHOD), id: 0, initial: 0.0, repeat: 1.0, random: 0.0 })
}

#[crate::probe::hit]
/// port: BaseEntity.ToggleNetworkPositionTick — `InvokeRandomized(NetworkPositionTick, rate,
/// rate - rate * 0.05, rate * 0.05)`, each argument rounded once from double (Mono).
pub fn position_tick(rate: f32) -> (&'static str, f32, f32, f32) {
    let r = f64::from(rate);
    let k = f64::from(0.05f32);
    ("BaseEntity.NetworkPositionTick", rate, (r - r * k) as f32, (r * k) as f32)
}

/// TABLE's invokes for every networked entity: (canonical sort key, phase key, action).
fn boot_invokes(world: &mut World) -> Vec<(String, String, InvokeAction)> {
    let fresh = boots_fresh(world);
    let clans = world.contains_resource::<crate::clans::Clans>();
    let lockstep = super::lockstep_on(world);
    let mut q = world.query::<(Entity, &Networkable, Has<crate::persist::save_list::Unsaved>)>();
    let world: &World = world;
    let prefabs = world.resource::<Prefabs>();
    let mut out = Vec::new();
    for (e, net, unsaved) in q.iter(world) {
        let Some(info) = prefabs.get(net.prefab_id) else { continue };
        let tick = info.position_tick.filter(|&(rate, fixed)| rate >= 0.0 && !fixed).map(|(rate, _)| position_tick(rate));
        // NPCVendingMachine.ServerInit: InvokeRandomized(Refill, 1, RefillTime, 0.1), per prefab
        let refill = crate::deployable::display::refill_time(world, net.prefab_id).map(|t| ("NPCVendingMachine.Refill", 1.0, t, 0.1));
        // ElectricGenerator.ServerInit queues ForcePuzzleReset only when !enableSaving; PostServerLoad (a load) always.
        // OfflineMetabolism is StartSleeping's: only a load starts an NPC asleep
        let skip = |m: &str| {
            (fresh && ((!unsaved && m == "ElectricGenerator.ForcePuzzleReset") || m == "BasePlayer.OfflineMetabolism"))
                // GhostShip overrides StartTimeout with nothing
                || (m == crate::spawn_group::junk_sink::CHECK_EMPTY && info.is("GhostShip"))
                || (m == crate::clans::HANDLE_EVENTS && !clans)
                || (m.starts_with("RelationshipManager.") && !(lockstep && crate::notify::relationship_port::CONTACTS))
        };
        let rows = TABLE.iter().filter(|r| info.is(r.0) && !skip(r.1)).map(|r| (r.1, r.2, r.3, r.4));
        let signal = crate::vehicle::engine::train_signal::start_invoke(world, e);
        let switches_off = crate::io::no_players_reset::timing(world, net.prefab_id).map(|(i, r, v)| (crate::io::no_players_reset::CHECK, i, r, v));
        let (i, r, v) = crate::item_physics::buoyant::CHECK_SLEEP_TIMING;
        let sleep = crate::item_physics::buoyant::placed_buoyancy(world, e).then_some((crate::item_physics::buoyant::CHECK_SLEEP, i, r, v));
        for (method, initial, repeat, random) in rows.chain(tick).chain(refill).chain(crate::deployable::display::order_refresh(world, net.prefab_id)).chain(signal).chain(switches_off).chain(sleep) {
            let Some(place) = super::place::entity_place(world, e, method) else { continue };
            let site = format!("{}/{method}/{place}", super::place::sender_type(&info.type_name, method));
            let key = format!("{site}/{:020}", net.id.0);
            let a = InvokeAction { key: Key::named(e, method), id: net.id.0, initial, repeat, random };
            out.push((key, site, a));
        }
    }
    out
}
