//! World clocks driven by vanilla's frame times and unsaved invoke phases: the bandit-camp auto
//! turrets' idle sweep, monument blockers' decay grace timer, food spoiling, the
//! livestock needs, NPC vending machines' sales countdown and horse decay; the relationship update
//! queue's runs (`relation_runs`) and loot refresh countdowns (`loot_countdown`), dung timer restarts (`dung_restart`) for their owners. A replay runs them on the recording's ticks (`rsf.pins` `clock_ticks`, tools/tap
//! ClockTap); without them (live play, older captures) they stay as loaded, but food spoils on
//! ours' own queue (`spoil_queue`). See
//! docs/server/PERSISTENCE.md § Disk form.

pub(crate) mod decay;
mod due;
pub mod fixed;
pub mod persistent_timer_port;
pub mod frames;
pub mod grid;
mod horse;
mod loot;
pub use loot::by_ticks as loot_by_ticks;
pub mod pins;
pub mod queues;
mod recorded;
pub mod refrigeration;
pub mod save_clock;
pub mod sentry;
pub mod spoil;
pub mod spoil_queue;
mod spoil_scan;
pub mod tick;
pub mod spoil_swap;
pub use spoil::refrigerate_food;
mod turret;
pub use turret::send_aim_dir;
pub mod vanilla;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, LivestockNeed};
use rsf_proto::generated::unityengine::Vector3;

use crate::entity::Networkable;
use crate::gather::pins::SpawnPins;
use crate::truth::Prefabs;
use pins::{ClockPins, Now, Tick, due};

fn entity(world: &World, id: u64) -> Option<Entity> {
    crate::entity::id_pins::pinned_entity(world, id)
}

fn now(world: &World) -> Now {
    Now {
        loaded: world.get_resource::<crate::persist::clocks::LoadedAt>().map_or(f32::NEG_INFINITY, |l| l.time),
        game: world.resource::<crate::sim::SimTime>().seconds(),
    }
}

/// The recorded `relations` runs due now as (SteamID, tick), after their frame's packets
/// (`frames::vanilla_now`; none while the pins' clock is held); `None` when the capture has none.
pub fn relation_runs(world: &mut World) -> Option<Vec<(u64, Tick)>> {
    let game = frames::vanilla_now(world).map_or(f32::NEG_INFINITY, |t| t as f32);
    let now = Now { game, ..now(world) };
    if world.get_resource::<SpawnPins>()?.clocks.relations.is_empty() {
        return relation_probe_runs(world);
    }
    let mut p = world.get_resource_mut::<SpawnPins>()?;
    Some(due(&mut p.clocks.relations, now).into_iter().map(|(_, user, t)| (user, t)).collect())
}

/// The probe-recorded runs (`relation_probes`) due by the pins' clock, oldest first; none while
/// it is held. Gap: they carry no realtime, so `lastSeenTime` is ours' (`contacts_seen`).
fn relation_probe_runs(world: &mut World) -> Option<Vec<(u64, Tick)>> {
    let clock = crate::populate::pinned::clock(world);
    let mut p = world.get_resource_mut::<SpawnPins>().filter(|p| !p.clocks.relation_probes.is_empty())?;
    let Some(clock) = clock else { return Some(Vec::new()) };
    let mut out = Vec::new();
    for (user, q) in &mut p.clocks.relation_probes {
        let Ok(user) = user.parse::<u64>() else { continue };
        while let Some(&(t, dt)) = q.front().filter(|r| r.0 <= clock) {
            q.pop_front();
            out.push((t, user, Tick::from(tick::TickData { dt: Some(dt), ..Default::default() })));
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    Some(out.into_iter().map(|(_, user, t)| (user, t)).collect())
}

/// How far from ours' start a recorded countdown start may be and still be this one.
const LOOT_REACH: f32 = 1.0;

/// Vanilla's refresh countdown of `id` that started at about this time, as (`Time.time` at its
/// start, length): the tick's own length (`dt`), else its `Random.Range(min, max)` from the
/// recovered state (`s0`, tools/replay loot_ticks.rs).
pub fn loot_countdown(world: &mut World, id: u64, min: f32, max: f32) -> Option<(f32, f32)> {
    let now = now(world);
    let mut p = world.get_resource_mut::<SpawnPins>()?;
    let q = p.clocks.loot.get_mut(&id.to_string())?;
    let at = |t: &Tick| t.tt.map_or(f32::NEG_INFINITY, f32::from_bits);
    while q.front().is_some_and(|t| at(t) <= now.loaded || at(t) < now.game - LOOT_REACH) {
        q.pop_front();
    }
    let t = q.front().filter(|t| at(t) <= now.game + LOOT_REACH)?;
    let len = t.dt().or_else(|| t.s0.map(|s| crate::rand::UnityRandom::from_state(s).range(min, max)));
    let started = at(t);
    q.pop_front();
    Some((started, len?))
}

/// The items of vanilla's refresh of `id` that `loot_countdown` takes next, as (uid, itemid)
/// (`pairs`; empty unless recorded).
pub fn loot_items(world: &World, id: u64) -> Vec<(u64, i32)> {
    let now = now(world);
    let at = |t: &Tick| t.tt.map_or(f32::NEG_INFINITY, f32::from_bits);
    let Some(q) = world.get_resource::<SpawnPins>().filter(|_| crate::entity::id_pins::vanilla_rows(world, id)).and_then(|p| p.clocks.loot.get(&id.to_string())) else {
        return Vec::new();
    };
    q.iter()
        .find(|t| at(t) > now.loaded && at(t) >= now.game - LOOT_REACH)
        .filter(|t| at(t) <= now.game + LOOT_REACH)
        .map_or_else(Vec::new, |t| t.pairs.iter().map(|p| (p[0], p[1] as u32 as i32)).collect())
}

/// Vanilla's spoil jobs on item `vanilla` run on ours' `ours` (an item ours had to give another uid).
pub fn alias_spoil(world: &mut World, vanilla: u64, ours: u64) {
    let Some(mut p) = world.get_resource_mut::<SpawnPins>().filter(|_| vanilla != 0 && vanilla != ours) else {
        return;
    };
    let c = &mut p.clocks;
    c.spoil_alias.insert(vanilla, ours);
    if let Some(early) = c.spoil_pending.remove(&vanilla) {
        c.spoil_pending.entry(ours).or_default().extend(early);
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimal.DropDung's timer restart — the last recorded dung timer start of `id`
/// after the load and by `save`, as (`Time.time` at the start, duration). The dung item itself is
/// not dropped (TODO: `SpawnDung`'s world item).
#[crate::probe::hit]
pub fn dung_restart(world: &World, id: u64, save: f32) -> Option<(f32, f32)> {
    let loaded = now(world).loaded;
    crate::entity::id_pins::vanilla_rows(world, id).then_some(())?;
    let q = world.get_resource::<SpawnPins>()?.clocks.dung.get(&id.to_string())?;
    q.iter()
        .rev()
        .filter_map(|t| Some((f32::from_bits(t.tt?), t.dt()?)))
        .find(|&(at, _)| at > loaded && at <= save)
}

/// `e`'s livestock needs (`TickableNeed` value, next tick): as the recorded ticks moved them, else
/// as loaded.
pub fn needs(world: &World, e: Entity) -> pins::Needs {
    let id = world.get::<Networkable>(e).map(|n| n.id.0).filter(|&id| crate::entity::id_pins::vanilla_rows(world, id));
    let ticked = world.get_resource::<SpawnPins>().zip(id).and_then(|(p, id)| p.clocks.animals.get(&id).cloned());
    ticked.unwrap_or_else(|| queues::loaded_needs(world, e))
}

/// port: AntiHack.ValidateAgainstTerrain's time slice in a replay that pins vanilla's checks
/// (tools/replay terrain_gate): whether vanilla checked `user` within this frame; `None` without
/// the pins (ours' own `frameCount`/net id phase, `rsf_antihack::terrain_due`). On the frame grid
/// by the check's frame: a wall stamp at a frame's start falls on either side of its step.
#[crate::probe::hit]
pub fn terrain_check_due(world: &World, user: u64) -> Option<bool> {
    let c = &world.get_resource::<SpawnPins>().filter(|p| !p.clocks.terrain_checks.is_empty())?.clocks;
    if !c.terrain_frames.is_empty()
        && let Some(due) = grid::steps_frame_of(world, c.terrain_frames.get(&user.to_string()).map_or(&[], Vec::as_slice))
    {
        return Some(due);
    }
    let checks = &c.terrain_checks;
    let Some(clock) = crate::populate::pinned::clock(world) else { return Some(false) };
    let from = clock - f64::from(world.resource::<crate::sim::SimTime>().delta);
    let ts = checks.get(&user.to_string());
    Some(ts.is_some_and(|ts| ts.get(ts.partition_point(|&t| t <= from)).is_some_and(|&t| t <= clock)))
}

/// The recorded ticks due (Inbound, every frame), oldest first per kind.
pub fn frame(world: &mut World) {
    let now = now(world);
    let herd_pinned = world.get_resource_mut::<SpawnPins>().is_some_and(|mut p| p.clocks.herd_recorded());
    if !herd_pinned {
        crate::livestock::overgrazed::expire_loaded(world, now.loaded);
    }
    if !world.get_resource_mut::<SpawnPins>().is_some_and(|mut p| p.clocks.spoil_recorded()) {
        let budget = if crate::determinism::unbudgeted(world) { usize::MAX } else { spoil_queue::JOBS_PER_FRAME };
        spoil_queue::run(world, budget, None);
    }
    let pins = world.get_resource_mut::<SpawnPins>().filter(|p| p.clocks.recorded || !p.clocks.vehicle_decay.is_empty());
    let Some(mut c) = pins.map(|mut p| std::mem::take(&mut p.clocks)) else {
        return;
    };
    let recorded = c.recorded;
    if recorded {
        run(world, &mut c, now);
    } else {
        // An older capture: only its probed vehicle decays (tools/replay `decay_ticks::anchor`).
        decay::run(world, &mut c, now);
    }
    world.resource_mut::<SpawnPins>().clocks = c;
    if recorded {
        loot::refreshes(world);
    }
}

fn run(world: &mut World, c: &mut ClockPins, now: Now) {
    for (at, id, tick) in due(&mut c.turret, now) {
        let Some(e) = entity(world, id) else { continue };
        let st = c.turrets.entry(id).or_insert_with(|| turret::init(world, e, &tick));
        match tick.dt() {
            Some(dt) => {
                if !crate::autoturret::replay::scheduled_tick(world, e, at) && !sentry::scheduled_tick(world, e, id, st, &mut c.sentries, at) {
                    turret::idle_tick(world, e, st, &tick, dt);
                    crate::autoturret::replay::idled(world, e, st);
                }
            }
            None => {
                let player = crate::autoturret::replay::send_state(world, e, st);
                let targeting = player.unwrap_or_else(|| c.sentries.has_target(world, id));
                turret::send_aim_dir(world, e, st.aim, &mut st.last_sent, targeting);
            }
        }
    }
    sentry::frame(world, &mut c.turrets, &mut c.sentries, now.game);
    crate::autoturret::replay::frame(world, &mut c.turrets, now.game);
    for (_, id, tick) in due(&mut c.decay, now) {
        let (Some(e), Some(dt)) = (entity(world, id), tick.dt()) else { continue };
        let loaded = world.get::<crate::entity::saved::Restored>(e).and_then(|r| r.0.monument_blocker.as_deref()).map_or(0.0, |m| m.grace_period_timer);
        queues::decay_tick(c.grace.entry(id).or_insert(loaded), dt);
    }
    // An aliased egg's uid is vanilla's for another item: that item's jobs are not the egg's.
    let recorded = due(&mut c.spoil, now);
    let budget = recorded.len();
    let jobs: Vec<(u64, f32)> = recorded
        .into_iter()
        .filter(|(_, uid, _)| c.spoil_alias.contains_key(uid) || !c.spoil_alias.values().any(|v| v == uid))
        .filter_map(|(_, uid, t)| Some((c.spoil_alias.get(&uid).copied().unwrap_or(uid), t.dt()?)))
        .collect();
    spoil::spoil(world, &mut c.spoil_pending, &mut c.spoil_index, &jobs);
    if c.spoil_recorded() {
        spoil_queue::run(world, budget, Some(spoil_queue::Recorded { spoil: &c.spoil, alias: &c.spoil_alias }));
    }
    let familiar = c.familiar_recorded();
    for (at, id, tick) in due(&mut c.needs, now) {
        let (Some(e), Some(dt)) = (entity(world, id), tick.dt()) else { continue };
        let Some(f) = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).and_then(|p| p.fields.livestock.clone()) else {
            continue;
        };
        let needs = c.animals.entry(id).or_insert_with(|| queues::loaded_needs(world, e));
        crate::livestock::condition::tick(world, e, &mut c.conditions, c.livestock_cond.get(&id).copied(), id, needs, dt);
        queues::tick_needs(needs, &f, &tick, dt);
        if !crate::livestock::milk::animal_dead(world, e) {
            if familiar {
                crate::livestock::familiarity::tick(world, e, at, dt);
            }
            crate::animal::brain::livestock_tick_frailty(world, id, at);
            crate::livestock::lead::tick_lead(world, e);
        }
    }
    for (at, id, tick) in due(&mut c.herd_familiar, now) {
        crate::livestock::familiarity::add_pinned(world, id, at, &tick);
    }
    for (_, id, tick) in due(&mut c.vending, now) {
        let (Some(e), Some(dt)) = (entity(world, id), tick.dt()) else { continue };
        let loaded = world.get::<crate::persist::disk::DiskOnly>(e).and_then(|d| d.0.vending_dynamic_pricing.as_deref()).map(|v| v.time_to_next_sales_update);
        let Some(left) = c.sales.get(&id).copied().or(loaded) else { continue };
        c.sales.insert(id, queues::hour_check(left, dt));
    }
    for (_, id, tick) in due(&mut c.horse_decay, now) {
        horse::decay(world, id, &tick);
    }
    decay::run(world, c, now);
    for (_, id, tick) in due(&mut c.car_damage, now) {
        let (Some(v), Some(hit), Some(d)) = (entity(world, id), tick.other.and_then(|h| entity(world, h)), tick.dt()) else { continue };
        crate::rand::with_scope(world, Some(id), |w| crate::vehicle::collision_damage::do_collision_damage(w, v, hit, d));
    }
    for (_, id, tick) in due(&mut c.heli_damage, now) {
        let (Some(h), Some(d)) = (entity(world, id), tick.dt()) else { continue };
        let max = tick.max.map(f32::from_bits);
        crate::rand::with_scope(world, Some(id), |w| crate::vehicle::heli_damage::delayed_impact_damage(w, h, d, max));
    }
    for (at, id, tick) in due(&mut c.herd_state, now) {
        crate::livestock::herd::enter_state(world, id, &tick);
        crate::livestock::kick::on_state(world, &mut c.kicks, id, &tick, at);
    }
    crate::livestock::kick::land_due(world, &mut c.kicks, &mut c.herd_blow, now.game);
    for (_, id, tick) in due(&mut c.herd_flag, now) {
        crate::livestock::herd::set_flag(world, id, &tick);
    }
    for (_, id, tick) in due(&mut c.herd_pose, now) {
        crate::livestock::save_pose::cache(c, id, &tick);
        crate::livestock::familiarity::cache(world, id);
    }
    for (_, id, tick) in due(&mut c.overgraze, now) {
        crate::livestock::overgrazed::spawn_pinned(world, id, &tick);
    }
    for (_, id, _) in due(&mut c.depleted_kill, now) {
        crate::livestock::overgrazed::kill_pinned(world, id);
    }
    for (_, user, tick) in due(&mut c.body, now) {
        crate::entity::body_facing::apply_due(world, user, &tick);
    }
}

/// The clocks' fields in `e`'s `Save`, once a recorded tick moved them.
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let (Some(p), Some(n)) = (world.get_resource::<SpawnPins>(), world.get::<Networkable>(e)) else { return };
    let c = &p.clocks;
    if let (Some(t), Some(a)) = (c.turrets.get(&n.id.0), msg.autoturret.as_mut()) {
        a.aim_dir = Vector3 { x: t.aim.x, y: t.aim.y, z: t.aim.z };
    }
    if let (Some(&g), Some(m)) = (c.grace.get(&n.id.0), msg.monument_blocker.as_mut()) {
        m.grace_period_timer = g;
    }
    if let (Some(needs), Some(l)) = (c.animals.get(&n.id.0), msg.livestock_animal.as_mut()) {
        l.needs = needs.iter().map(|&(need_value, need_tick)| LivestockNeed { need_value, need_tick }).collect();
    }
    if let (Some(&left), Some(v)) = (c.sales.get(&n.id.0), msg.vending_dynamic_pricing.as_mut()) {
        v.time_to_next_sales_update = left;
    }
}
