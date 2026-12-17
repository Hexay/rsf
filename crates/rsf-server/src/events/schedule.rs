//! The world's `EventSchedule`s (truth events.json): each counts game hours down once a second
//! and, at zero, re-rolls its wait and runs one of its `TriggeredEvent`s. `TriggeredEventPrefab`
//! spawns its prefab, `RoadBradleys` runs `bradley::road`; the other event types are not ported.

use bevy_ecs::prelude::*;

use super::data::{EventData, ScheduleDef, TriggeredEvent};
use crate::console::Arg;
use crate::entity::player::{Player, flags};
use crate::entity::{NetId, Networkable, Transform};
use crate::math::Vec3;
use crate::net::Outbox;
use crate::sim::SimTime;

/// `InvokeRepeating(RunSchedule, 1f, 1f)`.
const PERIOD: f32 = 1.0;

#[derive(Debug, Clone)]
pub struct Schedule {
    pub def: ScheduleDef,
    pub hours_remaining: f32,
    /// `lastRun`: `TOD_Sky.Cycle.DateTime.ToBinary()` at the last count, 0 before it.
    pub last_run: i64,
    /// `EventScheduleDynamicTickrate.tickRate`.
    pub tick_rate: f32,
    next_run: f32,
    /// The sender of its `RunSchedule` row on lockstep's handler, which then runs it ([`start_rows`]).
    sender: Option<Entity>,
}

/// `EventSchedule.allEvents`, in truth's order.
#[derive(Resource, Debug, Clone, Default)]
pub struct Schedules(pub Vec<Schedule>);

/// port: EventSchedule.OnEnable — every enabled schedule rolls its first wait and starts
/// `RunSchedule` (WorldSetup's load, before the first frame).
#[crate::probe::hit]
pub fn install(world: &mut World, data: &EventData) {
    let now = world.resource::<SimTime>().seconds();
    let mut out = Vec::new();
    for def in data.schedules.iter().filter(|d| d.enabled) {
        let hours_remaining = crate::rand::range(world, "EventSchedule.OnEnable", def.min_hours, def.max_hours);
        out.push(Schedule { def: def.clone(), hours_remaining, last_run: 0, tick_rate: 1.0, next_run: now + PERIOD, sender: None });
    }
    world.insert_resource(Schedules(out));
}

fn events_enabled(world: &World) -> bool {
    let v = world.get_resource::<crate::conn::convars::ConsoleVars>().and_then(|v| v.get("server.events"));
    v.is_none_or(|v| v.eq_ignore_ascii_case("true") || v == "1")
}

/// Each frame: the schedules whose `RunSchedule` is due.
pub fn frame(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let n = world.get_resource::<Schedules>().map_or(0, |s| s.0.len());
    for i in 0..n {
        let due = {
            let mut s = world.resource_mut::<Schedules>();
            let s = &mut s.0[i];
            let due = s.sender.is_none() && s.next_run <= now;
            if due {
                s.next_run += PERIOD;
            }
            due
        };
        if due {
            run_schedule(world, i);
        }
    }
}

const RUN: &str = "EventSchedule.RunSchedule";
const RUN_WIPE: &str = "EventScheduleWipeOffset.RunSchedule";

/// The start list's `RunSchedule` rows, one per schedule (its world GameObject the place); the
/// handler runs them from then on.
pub fn start_rows(world: &mut World) -> Vec<crate::determinism::boot_queue::Row> {
    let n = world.get_resource::<Schedules>().map_or(0, |s| s.0.len());
    (0..n)
        .map(|i| {
            let e = world.spawn_empty().id();
            let mut s = world.resource_mut::<Schedules>();
            let s = &mut s.0[i];
            s.sender = Some(e);
            let method = if s.def.ty == "EventScheduleWipeOffset" { RUN_WIPE } else { RUN };
            let site = format!("{}/{method}//assets/bundled/prefabs/world/{}.prefab@00000000,00000000,00000000", s.def.ty, s.def.name);
            let a = crate::entity::invoke_handler::InvokeAction { key: crate::entity::invoke_handler::Key::named(e, method), id: 0, initial: PERIOD, repeat: PERIOD, random: 0.0 };
            (format!("{site}/{:020}", 0), site, a)
        })
        .collect()
}

/// The handler's `RunSchedule` of the schedule `e` sends, when it is one.
pub fn run_method(world: &mut World, e: Entity, method: &str) -> bool {
    if method != RUN && method != RUN_WIPE {
        return false;
    }
    if let Some(i) = world.get_resource::<Schedules>().and_then(|s| s.0.iter().position(|s| s.sender == Some(e))) {
        run_schedule(world, i);
    }
    true
}

/// port: EventSchedule.RunSchedule — `EventScheduleWipeOffset.RunSchedule` returns while
/// `WipeTimer.serverinstance` is null, as on both test worlds (EVENTS.md § Schedules). TODO: the
/// cron wipe time for a world that places a WipeTimer.
#[crate::probe::hit]
fn run_schedule(world: &mut World, i: usize) {
    if !events_enabled(world) || world.resource::<Schedules>().0[i].def.ty == "EventScheduleWipeOffset" {
        return;
    }
    count_hours(world, i);
    if world.resource::<Schedules>().0[i].hours_remaining <= 0.0 {
        trigger(world, i);
    }
}

/// port: EventSchedule.CountHours — the game hours
/// since the last count (`(float)TotalSeconds / 60 / 60`, × `tickRate`).
/// port: EventScheduleDynamicTickrate.CountHours
#[crate::probe::hit]
fn count_hours(world: &mut World, i: usize) {
    let Some(binary) = world.get_resource::<crate::metabolism::tod::TodClock>().map(|c| c.binary()) else { return };
    let mut s = world.resource_mut::<Schedules>();
    let s = &mut s.0[i];
    if s.last_run != 0 {
        let ticks = (binary & TICKS) - (s.last_run & TICKS);
        let hours = (ticks as f64 / 10_000_000.0) as f32 / 60.0 / 60.0;
        s.hours_remaining -= if s.def.ty == "EventScheduleDynamicTickrate" { hours * s.tick_rate } else { hours };
    }
    s.last_run = binary;
}

/// `DateTime`'s tick bits (`ToBinary` keeps the kind above them).
const TICKS: i64 = 0x3FFF_FFFF_FFFF_FFFF;

/// port: EventSchedule.Trigger — the next wait, then a random one of its events.
#[crate::probe::hit]
pub fn trigger(world: &mut World, i: usize) {
    let def = world.resource::<Schedules>().0[i].def.clone();
    let n = def.events.len() as i32;
    let (hours, pick) = if n > 0 {
        crate::rand::range_then_int(world, "EventSchedule.Trigger", (def.min_hours, def.max_hours), (0, n))
    } else {
        (crate::rand::range(world, "EventSchedule.Trigger", def.min_hours, def.max_hours), 0)
    };
    world.resource_mut::<Schedules>().0[i].hours_remaining = hours;
    if let Some(ev) = def.events.get(pick as usize) {
        if ev.ty == "TriggeredEventPrefab" && crate::plugins::event_hooks::event_trigger(world, &def.name, ev) {
            return;
        }
        run_event(world, ev);
    }
}

/// port: TriggeredEventPrefab.RunEvent — `CreateEntity`, `TriggeredEventSpawn`, `Spawn`, then the
/// world notification. `TriggeredEventPostSpawn` (no ported receiver) and `Kill` are not ported,
/// nor other event types (bar `RoadBradleys`, `TravellingVendorEvent`), nor targets outside
/// `super::PORTED` (they would sit inert).
#[crate::probe::hit]
fn run_event(world: &mut World, ev: &TriggeredEvent) {
    if ev.ty == "RoadBradleys" {
        return super::bradley::road::run_road_bradleys(world);
    }
    if ev.ty == "TravellingVendorEvent" {
        return super::vendor::run_event(world);
    }
    let prefabs = world.resource::<crate::truth::Prefabs>();
    let ported = |path: &str| prefabs.id_of(path).and_then(|id| prefabs.get(id)).is_some_and(|p| super::PORTED.iter().any(|t| p.is(t)));
    let Some(path) = ev.target_prefab.as_deref().filter(|p| ev.ty == "TriggeredEventPrefab" && ported(p)) else {
        tracing::info!("[event] {} {:?} not ported", ev.ty, ev.target_prefab);
        return;
    };
    tracing::info!("[event] {path}");
    let Some(e) = super::spawn_with(world, path, Vec3::new(0.0, 0.0, 0.0), super::triggered_event_spawn) else { return };
    if ev.should_broadcast_spawn {
        let at = world.get::<Transform>(e).map_or(Vec3::new(0.0, 0.0, 0.0), |t| t.position);
        send_world_notification(world, ev.notification_type, at);
    }
}

/// port: BasePlayer.Server_SendWorldNotificationToAllActivePlayers — `Client_DoWorldNotification`
/// to every connected, awake player on the event's side of the deep sea (when a manager exists).
/// TODO: `IsInTutorial` players are skipped too.
#[crate::probe::hit]
pub fn send_world_notification(world: &mut World, kind: i32, at: Vec3) {
    let name = world.resource::<crate::truth::StringPool>().get("Client_DoWorldNotification");
    let mut args = kind.to_le_bytes().to_vec();
    for c in [at.x, at.y, at.z] {
        args.extend_from_slice(&c.to_le_bytes());
    }
    let manager = crate::deep_sea::instance(world).is_some();
    let event_in_sea = manager && crate::deep_sea::is_inside_deep_sea(at.into());
    for e in crate::admin::active_players(world) {
        if (manager && crate::deep_sea::is_entity_inside_deep_sea(world, e)) != event_in_sea {
            continue;
        }
        let (Some(p), Some(id)) = (world.get::<Player>(e), world.get::<Networkable>(e).map(|n| n.id)) else { continue };
        let Some(conn) = p.owner.filter(|_| !p.has(flags::SLEEPING)) else { continue };
        crate::entity::rpc::client_rpc(&mut world.resource_mut::<Outbox>(), conn, NetId(id.0), name, args.clone());
    }
}

/// port: EventSchedule.TriggerEvent (`eventschedule.triggerevent <name>`) — the enabled schedule
/// whose name contains `name` (an exact name wins among several).
#[crate::probe::hit]
pub fn trigger_event_command(world: &mut World, arg: &Arg) -> String {
    let want = arg.args.0.first().cloned().unwrap_or_default().to_lowercase();
    let names: Vec<String> = world.get_resource::<Schedules>().map_or(Vec::new(), |s| s.0.iter().map(|s| s.def.name.to_lowercase()).collect());
    let hits: Vec<&String> = names.iter().filter(|n| n.contains(&want)).collect();
    if want.is_empty() || hits.is_empty() {
        return format!("Unknown event - event list:\n\n{}", names.join("\n"));
    }
    let pick = hits.iter().find(|n| **n == &want).copied().unwrap_or(hits[0]).clone();
    let mut reply = String::new();
    for i in names.iter().enumerate().filter(|(_, n)| **n == pick).map(|(i, _)| i) {
        trigger(world, i);
        reply = format!("Triggered {}", world.resource::<Schedules>().0[i].def.name);
    }
    reply
}
