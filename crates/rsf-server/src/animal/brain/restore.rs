//! A window's mid-life brains. Vanilla saves no FSM state (a loaded animal starts over in
//! `WaitForNavmesh`), but a window opens on a running server: its animals are mid-roam, mid-idle.
//! With HerdTap's `gen2_state` records (each `SetState`, the pose, roam home and Random state
//! before it), ours re-enters each animal's last state before the start save as vanilla entered
//! it: from that pose, drawing from that Random state (roam destination, idle length, sleep
//! chance), with the FSM clock at the entry (the first tick's dt takes the elapsed time off a
//! montage loop), and the senses' tick phase when the mark recorded it. An animal first recorded
//! after the save waits for that entry and enters it the same way. A moving agent then walks
//! vanilla's recorded frames up to the save (the `frames` clock); without them it jumps to the
//! saved pose and re-paths. Unrecorded animals start fresh. docs/server/AI.md § Trace and mid-life restore.

use std::collections::{HashMap, VecDeque};

use bevy_ecs::prelude::*;
use rsf_ai::agent::tick::Frame;
use rsf_ai::fsm::{Fsm, StateId};

use super::host::Host;
use crate::clocks::pins::{ClockPins, Tick};
use super::entry_pins::{self, Forced};

/// An animal's last entry before the save and vanilla's frames from it to the save
/// (`Time.time` at each frame's start, `deltaTime`).
pub struct Entry {
    pub rec: Tick,
    frames: Vec<(f64, f32)>,
    /// The recorded `deltaTime`s of the frames from the entry's to the save's (excluded), when the
    /// record runs unbroken over them (`recorded_dts`).
    clip: Option<Vec<f32>>,
    /// First recorded after the save: entered at its own time, from its own pose.
    after: bool,
    /// Pin: a `WaitForNavMesh` entry's recorded exit — vanilla's async navmesh build finishing,
    /// which no save holds (docs/server/ANIMALS.md § Pins).
    nav_ready: Option<f64>,
    /// Its recorded entries up to this one (state, `Time.time`) and vanilla's frames from the
    /// first to this one: the FSM clock before it (`restore_ticks`).
    hist: Vec<(String, f64)>,
    pre: Vec<(f64, f32)>,
    /// Its recorded entries after this one (entry_pins.rs).
    later: std::collections::VecDeque<entry_pins::Pin>,
}

const WAIT_NAV: &str = "WaitForNavMesh";

/// Per net id, the animal's entry still to restore.
#[derive(Resource, Default)]
pub struct Pending {
    before: HashMap<u64, Entry>,
    /// Animals first recorded after the save: their state then is unknown, so the brain waits
    /// for that first entry and enters it as a restore.
    after: HashMap<u64, Entry>,
}

/// What a brain does this frame.
pub enum Due {
    Run,
    /// Its first recorded entry is still ahead.
    Wait,
    Enter(Box<Entry>),
}

fn bits(a: [u32; 3]) -> [f32; 3] {
    a.map(f32::from_bits)
}

/// Vanilla's frames starting in [`from`, `to`), as `clocks::frames` times them; a stretch the
/// records miss (before the first, between runs, after the last) is filled with their mean dt
/// (the agent walks it, not exactly). A run's frames follow on by construction (`recorded`).
fn frames_between(c: &ClockPins, from: f64, to: f64) -> Vec<(f64, f32)> {
    let dts: Vec<f32> = c.frames.iter().map(|&d| f32::from_bits(d)).collect();
    let rec = crate::clocks::grid::recorded(c);
    let fill = if dts.is_empty() { 1.0 / 30.0 } else { dts.iter().map(|&d| f64::from(d)).sum::<f64>() / dts.len() as f64 };
    let runs: std::collections::HashSet<usize> = c.frame_runs.iter().map(|r| r[0] as usize).collect();
    let mut out = Vec::new();
    let mut t = from;
    for (k, &(s, dt)) in rec.iter().enumerate().filter(|(_, r)| r.0 >= from && r.0 < to) {
        // gotcha: `dt` is deltaTime (since the frame before), so a long frame after a short one is no gap
        let may_gap = out.is_empty() || runs.contains(&k);
        while may_gap && s - t > fill {
            out.push((t, fill as f32));
            t += fill;
        }
        out.push((s, dt));
        t = s + f64::from(dt);
    }
    while t < to {
        out.push((t, fill as f32));
        t += fill;
    }
    out
}

/// The recorded frames whose `Time.time` (f32, as the entry's and the save's) is in [`from`,
/// `to`): their `deltaTime`s, or None across a break in the record (a run's own clock restarts:
/// within one, each start is the last plus its own dt, bit for bit: `clocks::grid::recorded`).
fn recorded_dts(c: &ClockPins, from: f32, to: f32) -> Option<Vec<f32>> {
    let rec = crate::clocks::grid::recorded(c);
    let i = rec.iter().position(|r| r.0 as f32 >= from).filter(|&i| rec[i].0 as f32 == from)?;
    let n = rec[i..].iter().position(|r| r.0 as f32 >= to).filter(|&n| rec[i + n].0 as f32 == to)?;
    // the save's frame too: the record runs on into it. A run (one tap flush) restarts at its own
    // f32 `Time.time`, which the f64 sum of f32 dts drifts from by under an f32 ulp: it follows
    // on (no frame missing) when it starts within half its own dt of the last start plus that dt.
    let span = &rec[i..=i + n];
    let follows = |a: &(f64, f32), b: &(f64, f32)| (b.0 - (a.0 + f64::from(b.1))).abs() < f64::from(b.1) / 2.0;
    span.windows(2).all(|w| follows(&w[0], &w[1])).then(|| span[..n].iter().map(|r| r.1).collect())
}

/// Startup: the entries the save's time already passed (later ones are vanilla's own decisions).
pub fn install(world: &mut World) {
    let loaded = world.get_resource::<crate::persist::clocks::LoadedAt>().map(|l| l.time);
    let Some((loaded, pins)) = loaded.zip(world.get_resource::<crate::gather::pins::SpawnPins>()) else { return };
    let c = &pins.clocks;
    let mut p = Pending::default();
    for (k, q) in &c.gen2_state {
        let Ok(id) = k.parse::<u64>() else { continue };
        let Some(last) = q.iter().rfind(|t| t.tt.is_some_and(|tt| f32::from_bits(tt) <= loaded)).map(|l| start_rewrite(q, l)) else {
            if let Some(first) = q.iter().find(|t| t.tt.is_some() && t.state.as_deref() != Some("Dead")) {
                // the start mark's rewrite of this entry carries its sense and FSM clocks and target
                // (ai9-bears 26185); an entry still current at the end mark has a later one too
                // TODO(exact): those are the mark's; a sense tick between the entry and the mark is skipped
                let first = q.iter().find(|t| t.tt == first.tt && t.state == first.state && t.sense.is_some()).unwrap_or(first);
                let later = first.tt.map(|tt| entry_pins::after(q, tt)).unwrap_or_default();
                p.after.insert(id, Entry { rec: first.clone(), frames: Vec::new(), clip: Some(Vec::new()), after: true, nav_ready: None, hist: Vec::new(), pre: Vec::new(), later });
            }
            continue;
        };
        let from = last.tt.map_or(0.0, |tt| f64::from(f32::from_bits(tt)));
        let frames = if c.frames.is_empty() { Vec::new() } else { frames_between(c, from, f64::from(loaded)) };
        let clip = recorded_dts(c, from as f32, loaded);
        let waiting = last.state.as_deref() == Some(WAIT_NAV);
        let exit = q.iter().filter_map(|t| Some((t.state.as_deref()?, f64::from(f32::from_bits(t.tt?))))).find(|&(s, tt)| tt > from && s != WAIT_NAV);
        // no exit recorded: vanilla still waited when the capture ended
        let nav_ready = waiting.then(|| exit.map_or(f64::INFINITY, |(_, tt)| tt));
        let tt = |t: &Tick| t.tt.map(|b| f64::from(f32::from_bits(b)));
        let hist: Vec<(String, f64)> = q.iter().filter_map(|t| Some((t.state.clone()?, tt(t)?))).filter(|r| r.1 <= from).collect();
        let pre = match hist.first() {
            Some(&(_, t0)) if t0 < from && !c.frames.is_empty() => frames_between(c, t0, from),
            _ => Vec::new(),
        };
        let later = last.tt.map(|tt| entry_pins::after(q, tt)).unwrap_or_default();
        p.before.insert(id, Entry { rec: last.clone(), frames, clip, after: false, nav_ready, hist, pre, later });
    }
    tracing::info!("ai restore: {} animals' states before the save, {} first entered after it", p.before.len(), p.after.len());
    world.insert_resource(p);
}

/// Animal `uid`'s restore at sim time `now`: its entry before the save (once), or, for one first
/// recorded after it, a wait until that entry's time.
pub fn take(world: &mut World, uid: u64, now: f64) -> Due {
    let Some(mut p) = world.get_resource_mut::<Pending>() else { return Due::Run };
    if let Some(e) = p.before.remove(&uid) {
        return Due::Enter(Box::new(e));
    }
    let Some(tt) = p.after.get(&uid).and_then(|e| e.rec.tt) else { return Due::Run };
    if now < f64::from(f32::from_bits(tt)) {
        return Due::Wait;
    }
    p.after.remove(&uid).map_or(Due::Run, |e| Due::Enter(Box::new(e)))
}

/// Vanilla's FSM ticks from an entry over `frames`: the transition forced a tick on the next frame,
/// then one at the first frame `SLOW_REFRESH` on; when the next one is due. Ours' first tick still
/// counts from the entry (one dt over the skipped ticks). Without frames, at once.
fn refresh_phase(entered: f64, frames: &[(f64, f32)]) -> f64 {
    let mut next = entered;
    for &(t, _) in frames.iter().filter(|f| f.0 > entered) {
        if t >= next {
            next = t + rsf_ai::fsm::SLOW_REFRESH;
        }
    }
    next
}

/// port: Rust.Ai.Gen2.FSMComponent.SetState (vanilla's entry of `rec.state`, replayed)
#[crate::probe::hit]
pub(super) fn enter(fsm: &mut Fsm<Host>, h: &mut Host, e: &Entry) {
    let rec = &e.rec;
    let (Some(name), Some(s0), Some(tt), Some(pos)) = (rec.state.as_deref(), rec.s0, rec.tt, rec.pos) else { return };
    if name == "Dead" {
        return;
    }
    let Some(id) = fsm.find(name) else { return tracing::warn!("ai restore: no state {name}") };
    if let (Some(home), Some(r)) = (rec.home, h.parts.prefab.clone().states.get("Roam")) {
        h.parts.bodies.set_home(r, bits(home));
    }
    let entered = f64::from(f32::from_bits(tt));
    let saved = seed(h, e, pos);
    let now = std::mem::replace(&mut h.now, entered);
    h.forced = Some(Forced::restore(s0));
    fsm.set_state(h, id, (), None);
    h.forced = None;
    h.parts.entry_pins = e.later.clone();
    pin_destination(h, rec, name, entered);
    h.now = now;
    let clocked = clock(fsm, e, entered);
    if let Some((hist, ticks)) = &clocked {
        super::restore_ticks::restore_checks(fsm, hist, ticks);
    }
    super::restore_ticks::apply_mark(fsm, rec);
    elapse_montage(h, fsm.last_tick, clocked.as_ref().map(|c| c.1.as_slice()), name, entered);
    if let (Some(c), Some(b)) = (&mut h.parts.critter, rec.interest) {
        c.mind.last_interest = f32::from_bits(b);
    }
    walk(h, e, saved);
    mark_pose(h, e);
}

/// Entry `last`'s rewrite at the window's start mark, when the capture has one: its sense and FSM
/// clocks and pose are the window's (the last rewrite of an entry still current is the end mark's).
fn start_rewrite<'a>(q: &'a VecDeque<Tick>, last: &'a Tick) -> &'a Tick {
    q.iter().find(|t| t.start && t.tt == last.tt && t.state == last.state).unwrap_or(last)
}

/// The start mark's pose (where vanilla's stood as the window opened) over the seeded one: an
/// entry's row has the pose at the entry. Gotcha: the mark comes after the save (ai14: 0.7 s), so an
/// agent that walked vanilla's frames up to the save keeps that position (the mark's would lead it).
fn mark_pose(h: &mut Host, e: &Entry) {
    let rec = &e.rec;
    let (true, Some(p), Some(r)) = (rec.start, rec.mark_pos, rec.mark_rot) else { return };
    let (Some(a), Some(nav)) = (&mut h.parts.agent, &h.nav) else { return };
    let walked = a.following && !e.after && !e.frames.is_empty();
    let p = bits(p);
    if !walked && !rsf_ai::math::approx_eq(a.position, p) {
        a.relocate(nav, p, h.now as f32);
    }
    let e = bits(r);
    let q = crate::math::unity::euler(rsf_physics::v3(e[0], e[1], e[2]));
    a.rotation = [q.x, q.y, q.z, q.w];
}

/// A restored montage loop (Idle, Sleep) less the `OnStateUpdate` dts vanilla ran between the entry
/// and the FSM's last tick (the mark's `_lastTickTime`; ours' first tick's dt covers the rest from
/// there): each simulated tick's up to it. Its clip stays at its start: a clip vanilla ended before
/// the save re-picked by an unrecorded draw (counted).
fn elapse_montage(h: &mut Host, last_tick: Option<f64>, ticks: Option<&[(f64, rsf_ai::fsm::StateId)]>, name: &str, entered: f64) {
    let dts: Vec<f32> = match last_tick.filter(|&l| l > entered) {
        Some(last) => {
            let between = ticks.unwrap_or_default().iter().map(|r| r.0).filter(|&t| t > entered && t < last);
            let stops: Vec<f64> = std::iter::once(entered).chain(between).chain(std::iter::once(last)).collect();
            stops.windows(2).map(|w| (w[1] - w[0]) as f32).collect()
        }
        None => Vec::new(),
    };
    if !h.parts.bodies.elapse(name, &dts) {
        return;
    }
    let spent = (h.now - entered) as f32;
    let clip = h.parts.current.map(|i| &h.parts.clips[i].m).filter(|m| m.speed > 0.0 && spent > m.length / m.speed);
    if let Some(m) = clip {
        tracing::warn!(target: "rsf_server::validate", "ai restore: montage {name} clip ({}s) ended {spent}s after its entry: re-pick draw unrecorded, clip restarts", m.length / m.speed);
    }
}

/// [`enter`] for a predator graph `fsm` over `p` (its bodies lent): the same entry, the predator
/// Roam body's home. Wolf2 has no `Trans_NoPlayerConnectionsInRange`, so no checks to restore.
pub(super) fn enter_predator(fsm: &mut Fsm<super::predator::Predator>, p: &mut super::predator::Predator, e: &Entry) {
    let rec = &e.rec;
    let (Some(name), Some(s0), Some(tt), Some(pos)) = (rec.state.as_deref(), rec.s0, rec.tt, rec.pos) else { return };
    if name == "Dead" {
        return;
    }
    let Some(id) = fsm.find(name) else { return tracing::warn!("ai restore: no state {name}") };
    // TODO(exact): captures before HerdTap's predator `home` leave the roam's home at ours' first
    // roam (ai9-bears 27878: vanilla's 2nd roam heads home from beyond homeRadius, ours' doesn't)
    if let Some(home) = rec.home {
        p.bodies.set_roam_home(bits(home));
    }
    let entered = f64::from(f32::from_bits(tt));
    let saved = seed(&mut p.host, e, pos);
    let now = std::mem::replace(&mut p.host.now, entered);
    p.host.forced = Some(Forced::restore(s0));
    fsm.set_state(p, id, Default::default(), None);
    p.host.forced = None;
    p.host.parts.entry_pins = e.later.clone();
    pin_destination(&mut p.host, rec, name, entered);
    p.host.now = now;
    step_clip(&mut p.host, e);
    clock(fsm, e, entered);
    super::restore_ticks::apply_mark_clock(fsm, rec);
    walk(&mut p.host, e, saved);
    mark_pose(&mut p.host, e);
}

/// An entry re-paths to vanilla's recorded destination where ours' pick can't match it: a Roam
/// recorded without `home` (captures before HerdTap's: ours lacks the away-from-home scoring), a
/// Flee (its threat's pose at the entry, before the window, is unknown to ours).
fn pin_destination(h: &mut Host, rec: &Tick,name: &str, entered: f64) {
    let pinned = match name {
        "Roam" => rec.home.is_none(),
        "Flee" => true,
        _ => false,
    };
    if let (true, Some(t), Some(a), Some(nav)) = (pinned, rec.target, &mut h.parts.agent, &h.nav)
        && a.following
        && !rsf_ai::math::approx_eq(a.destination(), bits(t))
    {
        a.retarget(nav, bits(t), entered as f32);
    }
}

/// The entry's clip through vanilla's `PlayServerTick`s up to the save: one per recorded frame
/// from the entry's on, each by its `deltaTime`. TODO(exact): a broken record's frames (the
/// filled `frames` instead); a root-motion clip's moves (left at the entry's pose).
fn step_clip(h: &mut Host, e: &Entry) {
    let dt = h.dt;
    let filled: Vec<f32>;
    let dts = match &e.clip {
        Some(d) => d,
        None => {            filled = e.frames.iter().map(|f| f.1).collect();
            &filled
        }
    };
    for &d in dts {
        let Some(i) = h.parts.current.filter(|&i| h.parts.clips[i].rm.is_none()) else { break };
        h.dt = d;
        h.montage_tick();
        if h.parts.current != Some(i) {
            break;
        }
    }
    h.dt = dt;
}

/// The animal's health at the window's start mark, which a spawn after the save (or damage between
/// the save and the mark) leaves unsaved: r27 wolf 28966 at 120/150, so a bite crosses half-health.
pub(super) fn seed_health(world: &mut World, e: Entity, entry: &Entry) {
    if let (true, Some(h)) = (entry.rec.start, entry.rec.health) {
        crate::combat::hurt::set_health(world, e, f32::from_bits(h));
    }
}

/// The senses target at the mark (`mark_target`), else the entry's (`other`), on `senses`, set
/// before the tick's target facts are read (tick.rs), so the restored state's `FindTarget` sees it.
pub(super) fn seed_target(senses: &mut rsf_ai::senses::Senses, e: &Entry) {
    if let Some([t, at]) = e.rec.mark_target {
        senses.target = (t != 0).then_some(t);
        senses.last_target_time = (t != 0).then(|| f64::from_bits(at));
        return;
    }
    if let (Some(t), Some(tt)) = (e.rec.other, e.rec.tt) {
        senses.target = Some(t);
        senses.last_target_time = Some(f64::from(f32::from_bits(tt)));
    }
}

/// The host side of an entry at `entered`: the pinned navmesh exit, the senses' tick phase, the
/// agent placed at the entry's pose at the entry's recorded speed (else from rest); the pose it had.
fn seed(h: &mut Host, e: &Entry, pos: [u32; 3]) -> Option<rsf_ai::math::V3> {
    let rec = &e.rec;
    h.parts.nav_ready_at = e.nav_ready;
    if let Some([next, last]) = rec.sense {
        h.parts.sight.next_refresh = f64::from_bits(next);
        h.parts.sight.last_tick = Some(f64::from_bits(last));
    }
    let saved = h.parts.agent.as_ref().map(|a| a.position);
    if let (Some(a), Some(nav)) = (&mut h.parts.agent, &h.nav) {
        a.place(nav, bits(pos));
        if let (Some(s), Some(d)) = (rec.speed, rec.damp) {
            a.set_current_speed(f32::from_bits(s), f32::from_bits(d));
        }
        if let Some(r) = rec.rot {
            let e = bits(r);
            let q = crate::math::unity::euler(rsf_physics::v3(e[0], e[1], e[2]));
            a.rotation = [q.x, q.y, q.z, q.w];
        }
    }
    saved
}

/// A restored entry's history (state, entry time) and vanilla's ticks over it (time, state).
type Clock = (Vec<(StateId, f64)>, Vec<(f64, StateId)>);

/// The FSM clock after the entry: vanilla's ticks over the recorded frames when the history maps
/// onto `fsm`'s states (returned with them), else the entry's own refresh phase.
fn clock<H: rsf_ai::fsm::Host>(fsm: &mut Fsm<H>, e: &Entry, entered: f64) -> Option<Clock> {
    fsm.last_tick = Some(entered);
    fsm.next_refresh = refresh_phase(entered, &e.frames);
    let hist: Vec<_> = e.hist.iter().filter_map(|(s, t)| Some((fsm.find(s)?, *t))).collect();
    if hist.len() != e.hist.len() {
        return None;
    }
    match (hist.is_empty(), fsm.current) {
        (true, Some(s)) => fsm.spend_cooldowns(&[(s, entered)]),
        _ => fsm.spend_cooldowns(&hist),
    }
    if e.frames.is_empty() {
        return None;
    }
    let frames: Vec<_> = e.pre.iter().chain(&e.frames).copied().collect();
    let (ticks, next) = super::restore_ticks::ticks(fsm, &hist, &frames);
    fsm.next_refresh = next;
    Some((hist, ticks))
}

/// A moving agent walks vanilla's frames up to the save (without them: back to the saved pose,
/// re-pathed).
fn walk(h: &mut Host, e: &Entry, saved: Option<rsf_ai::math::V3>) {
    let (Some(a), Some(nav)) = (&mut h.parts.agent, &h.nav) else { return };
    if !a.following || e.after {
        return;
    }
    if e.frames.is_empty() {
        if let Some(p) = saved {
            a.relocate(nav, p, h.now as f32);
        }
        return;
    }
    // TODO(exact): the smoothed delta before the entry; the first frame's stands in for it
    let mut smooth = rsf_unity::time::SmoothDelta::steady(e.frames[0].1);
    for &(t, dt) in &e.frames {
        smooth.advance(dt);
        a.tick(nav, Frame { dt, smooth_dt: smooth.seconds(), time: t as f32 });
    }
}
