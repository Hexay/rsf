//! `LivestockAnimal.NeedsQueue`: a replay's recorded jobs, else ours' own run of the list (det runs,
//! `rsf.livestock.live`, a server whose herd has its brains and navmesh; without them its needs stay as loaded).

use std::collections::HashMap;
use std::time::Instant;

use bevy_ecs::prelude::*;
use rsf_ai::livestock::flags as ls;
use rsf_ai::livestock::gates::{NeedsJob, run_needs_job};

use super::pins::{ClockPins, Needs, Now, Tick, due};
use super::queues::{self, DRINKING, GRAZING, SLEEPING, TROUGH};
use super::tick::TickData;
use crate::animal::brain::livestock_needs as brain;
use crate::base::flags;
use crate::entity::Networkable;
use crate::gather::pins::SpawnPins;
use crate::livestock::condition::{self, Condition};
use crate::livestock::feed;
use crate::populate::tick::PopulationTick;
use crate::truth::Prefabs;
use crate::truth::livestock::LivestockFields;

/// `ServerMgr.Update`'s `NeedsQueue.RunList(0.1f)`.
const BUDGET_MS: f64 = 0.100_000_001_490_116_12;

/// `NeedsQueue.workList` (a ListHashSet: `Remove` swap-removes) with each animal's `lastNeedsTick`
/// (`Time.time` then), and `currentIndex`.
#[derive(Debug, Default)]
pub struct NeedsQueue {
    list: Vec<(Entity, f32)>,
    current: usize,
    /// `LivestockCensus.TroughItemsEaten`.
    pub trough_items_eaten: i32,
}

impl NeedsQueue {
    /// `ServerInit`: `NeedsQueue.Add(this)`, `lastNeedsTick = 0`.
    pub fn add(&mut self, e: Entity, now: f32) {
        if !self.contains(e) {
            self.list.push((e, now));
        }
    }

    pub fn remove(&mut self, e: Entity) {
        if let Some(i) = self.list.iter().position(|a| a.0 == e) {
            self.list.swap_remove(i);
        }
    }

    pub fn contains(&self, e: Entity) -> bool {
        self.list.iter().any(|a| a.0 == e)
    }

    /// The animal at `currentIndex` and its `timeSince`, its clock started over; `None`: a slot a
    /// job's kill emptied.
    fn begin(&mut self, now: f32) -> Option<(Entity, f32)> {
        let (e, last) = self.list.get_mut(self.current)?;
        let since = now - *last;
        *last = now;
        Some((*e, since))
    }
}

/// One job's `TickNeeds` alone, `timeSince` off `this`' `lastNeedsTick` in the queue (the vector bench).
#[crate::probe::invoker("Rust.Ai.Gen2.LivestockAnimal.TickNeeds")]
fn tick_one(world: &mut World, this: Entity) {
    let now = crate::determinism::start::time(world);
    let Some(id) = world.get::<Networkable>(this).map(|n| n.id.0) else { return };
    let mut t = world.resource_mut::<PopulationTick>();
    let Some(a) = t.1.needs_queue.list.iter_mut().find(|a| a.0 == this) else { return };
    let dt = now - std::mem::replace(&mut a.1, now);
    Job { world, e: this, id, at: now, dt, recorded: None }.tick_needs();
}

fn set_last_tick(world: &mut World, e: Entity, at: f32) -> Result<(), String> {
    let mut t = world.get_resource_mut::<PopulationTick>().ok_or("no PopulationTick")?;
    let q = &mut t.1.needs_queue;
    q.remove(e);
    q.add(e, at);
    Ok(())
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "lastNeedsTick",
        read: |w, e| w.get_resource::<PopulationTick>()?.1.needs_queue.list.iter().find(|a| a.0 == e).map(|a| crate::probe::V::F32(a.1)),
        set: Some(|w, e, v| set_last_tick(w, e, rsf_vectors::format::f32_of(v).ok_or("not a float")?)),
    }
}

crate::probe::inventory::submit! {
    crate::watch::Static {
        path: "Rust.Ai.Gen2.LivestockCensus.<TroughItemsEaten>k__BackingField",
        read: |w| w.get_resource::<PopulationTick>().map_or(crate::probe::V::Null, |t| crate::probe::V::Int(t.1.needs_queue.trough_items_eaten.into())),
        set: Some(|w, v| {
            let n = v.as_i64().and_then(|n| n.try_into().ok()).ok_or("not an int")?;
            w.get_resource_mut::<PopulationTick>().ok_or("no PopulationTick")?.1.needs_queue.trough_items_eaten = n;
            Ok(())
        }),
    }
}

/// Whether ours runs the queue this frame, after `ServerMgr.Update`'s water catchers.
// TODO(exact): a wire replay whose capture lacks the jobs runs none; a wall-clock budget there would make it differ run to run
pub fn runs_own(world: &mut World) -> bool {
    let cfg = world.resource::<crate::config::ServerConfig>();
    // vanilla always runs it; a herd that can't walk to food would starve
    let own = if cfg.pins.is_some() { cfg.ai.livestock_live } else { crate::animal::brain::livestock_walks(world) };
    (own || crate::determinism::unbudgeted(world)) && !world.get_resource_mut::<SpawnPins>().is_some_and(|mut p| p.clocks.needs_recorded())
}

/// The frame's run on `RunList`'s stopwatch (det runs: no budget, `determinism::unbudgeted`).
pub fn run_own(world: &mut World) {
    if crate::determinism::unbudgeted(world) {
        return run_list(world, || false);
    }
    let start = Instant::now();
    // Stopwatch.Elapsed counts whole 100 ns ticks
    run_list(world, || (start.elapsed().as_nanos() / 100) as f64 / 10_000.0 >= BUDGET_MS);
}

/// port: PersistentObjectWorkQueue.RunList — over `LivestockNeedsQueue`; `spent`: the stopwatch passed
/// the budget, asked after each job. The count is read once: a job that kills its animal moves the
/// last one into its slot, past the index, and that one waits for the next frame.
#[crate::probe::hit]
pub fn run_list(world: &mut World, mut spent: impl FnMut() -> bool) {
    let now = crate::determinism::start::time(world);
    let Some(mut t) = world.get_resource_mut::<PopulationTick>() else { return };
    let q = &mut t.1.needs_queue;
    let count = q.list.len();
    if count == 0 {
        return;
    }
    if q.current >= count {
        q.current = 0;
    }
    let first = q.current;
    loop {
        if let Some((e, dt)) = world.resource_mut::<PopulationTick>().1.needs_queue.begin(now)
            && let Some(id) = world.get::<Networkable>(e).map(|n| n.id.0)
        {
            run_needs_job(&mut Job { world: &mut *world, e, id, at: now, dt, recorded: None });
        }
        let q = &mut world.resource_mut::<PopulationTick>().1.needs_queue;
        q.current = if q.current + 1 >= count { 0 } else { q.current + 1 };
        if q.current == first || spent() {
            return;
        }
    }
}

/// The recorded jobs due.
pub fn run_recorded(world: &mut World, c: &mut ClockPins, now: Now) {
    for (at, id, tick) in due(&mut c.needs, now) {
        let (Some(e), Some(dt)) = (super::entity(world, id), tick.dt()) else { continue };
        run_needs_job(&mut Job { world: &mut *world, e, id, at, dt, recorded: Some((&mut *c, &tick)) });
    }
}

/// One animal's job at `Time.time` `at`, `dt` after its last; `recorded`: vanilla's, on the pins
/// `run` holds.
struct Job<'a> {
    world: &'a mut World,
    e: Entity,
    id: u64,
    at: f32,
    dt: f32,
    recorded: Option<(&'a mut ClockPins, &'a Tick)>,
}

impl NeedsJob for Job<'_> {
    fn gone(&mut self) -> bool {
        self.world.get::<Networkable>(self.e).is_none()
    }

    fn is_dead(&mut self) -> bool {
        crate::livestock::milk::animal_dead(self.world, self.e)
    }

    fn tick_needs(&mut self) {
        let (world, e, id, dt) = (&mut *self.world, self.e, self.id, self.dt);
        if let Some((c, tick)) = &mut self.recorded {
            let start = c.livestock_cond.get(&id).copied();
            tick_animal(world, e, id, dt, &mut c.animals, &mut c.conditions, Source::Recorded(tick, start));
            return;
        }
        let Some(mut p) = world.get_resource_mut::<SpawnPins>() else { return };
        let (mut animals, mut conditions) = (std::mem::take(&mut p.clocks.animals), std::mem::take(&mut p.clocks.conditions));
        tick_animal(world, e, id, dt, &mut animals, &mut conditions, Source::Own(self.at));
        let c = &mut world.resource_mut::<SpawnPins>().clocks;
        (c.animals, c.conditions) = (animals, conditions);
    }

    fn tick_familiarity(&mut self) {
        if self.recorded.as_mut().is_none_or(|(c, _)| c.familiar_recorded()) {
            crate::livestock::familiarity::tick(self.world, self.e, self.at, self.dt);
        }
    }

    fn tick_frailty(&mut self) {
        crate::animal::brain::livestock_tick_frailty(self.world, self.id, self.at);
    }

    fn tick_lead(&mut self) {
        crate::livestock::lead::tick_lead(self.world, self.e);
    }
}

/// Whose job it is: vanilla's (its AI state, the window start's `livestock_cond`) or ours'.
#[derive(Clone, Copy)]
enum Source<'a> {
    Recorded(&'a Tick, Option<(u32, bool)>),
    /// At `Time.time`.
    Own(f32),
}

/// port: Rust.Ai.Gen2.LivestockAnimal.TickNeeds — on `e`'s held state.
// TODO(exact): a recorded job leaves PersonalSpace as loaded and, with no FSM of ours, a trough's food uneaten
#[crate::probe::port(this = e, vector = skip("tick_one"))]
fn tick_animal(world: &mut World, e: Entity, id: u64, dt: f32, animals: &mut HashMap<u64, Needs>, conditions: &mut HashMap<u64, Condition>, from: Source) {
    let Some(f) = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).and_then(|p| p.fields.livestock.clone()) else {
        return;
    };
    let needs = animals.entry(id).or_insert_with(|| queues::loaded_needs(world, e));
    if let Source::Own(at) = from {
        condition::tick(world, e, conditions, condition::Start::Known, id, needs, dt);
        let tick = Tick::from(TickData { dt: Some(dt.to_bits()), flags: Some(state(world, e)), ..Default::default() });
        let space = needs.get(1).and_then(|&(value, next)| if next - dt > 0.0 { None } else { Some((value, next - dt)) });
        queues::tick_needs(needs, &f, &tick, dt);
        if let (Some((value, next)), Some(n)) = (space, needs.get_mut(1)) {
            n.0 = brain::tick_personal_space(world, e, value, at, f.need_tick_frequency - next);
        }
        eat(world, e, &tick, needs, &f, dt);
    } else if let Source::Recorded(tick, start) = from {
        condition::tick(world, e, conditions, condition::Start::Pinned(start), id, needs, dt);
        queues::tick_needs(needs, &f, tick, dt);
        eat(world, e, tick, needs, &f, dt);
    }
}

/// `TickNeeds`' grazing fill of an animal whose FSM holds a trough.
fn eat(world: &mut World, e: Entity, tick: &Tick, needs: &mut Needs, f: &LivestockFields, dt: f32) {
    if tick.has(GRAZING)
        && tick.has(TROUGH)
        && let Some((trough, mut stored)) = brain::grazing_trough(world, e)
        && let Some((fullness, _)) = needs.first_mut()
    {
        feed::graze_trough(world, e, trough, &f.params, &mut stored, fullness, f.fullness_fill_rate * dt);
        brain::store_trough_fullness(world, e, stored);
    }
}

/// What `TickNeeds` asks of `e`'s state, as a recorded tick's flags.
fn state(world: &World, e: Entity) -> u8 {
    let has = |f: u32| flags::has(world, e, f as i32);
    let bit = |on: bool, b: u8| if on { b } else { 0 };
    bit(crate::metabolism::sun::is_night(world) || has(ls::SLEEPING) || has(ls::RESTING), SLEEPING)
        | bit(has(ls::GRAZING), GRAZING)
        | bit(brain::grazing_trough(world, e).is_some(), TROUGH)
        | bit(has(ls::DRINKING), DRINKING)
}
