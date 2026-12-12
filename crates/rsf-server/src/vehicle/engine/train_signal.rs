//! `TrainSignal`: a tunnel signal's track sections (`SetUpSignal`'s 500 m walk back along the
//! track to the next signal) and its light, refreshed every 1 ± 0.1 s. Lockstep's start list holds
//! a boot signal's refresh ([`start_invoke`]); later ones queue it; off lockstep ours' timer.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_physics::{Vec3, v3};

use super::train_track::{self, SplineStep};
use crate::base::flags::{self, RESERVED1, RESERVED2, RESERVED3};
use crate::entity::invoke::{Invoke, schedule};
use crate::entity::invoke_handler::{InvokeHandler, invoke_randomized};
use crate::entity::Networkable;
use crate::math::unity as u;
use crate::truth::trains::TrainTracks;

pub const REFRESH: &str = "TrainSignal.RefreshLightState";
const REFRESH_INITIAL: f32 = 1.0;
pub(super) const REFRESH_REPEAT: f32 = 1.0;
pub(super) const REFRESH_RANDOM: f32 = 0.1;
/// `SetUpSignal`'s walk.
const LOOKAHEAD: f32 = 500.0;
/// `ProcessSplineSection`: a signal nearer the walk's start than this is not the next one.
const MIN_GAP: f32 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Light {
    #[default]
    None,
    Green,
    Yellow,
    Red,
}

/// A train car's `FrontTrackSection` / `FrontWheelSplineDist` (it is a track user of that spline).
#[derive(Component, Debug, Clone, Copy)]
pub struct TrackUser {
    pub spline: usize,
    pub dist: f32,
}

/// `ourSpline` / `ourSplineDist`, `ourSplines`, `nextSignal`, `lightState`, `prevTargetLightState`.
#[derive(Component, Debug, Clone, Default)]
pub struct Signal {
    spline: usize,
    pub(super) dist: f32,
    sections: Vec<(usize, f32, f32)>,
    pub(super) next: Option<Entity>,
    pub(super) light: Light,
    pub(super) prev_target: Light,
    /// `SetUpSignal` ran.
    set_up: bool,
}

/// port: TrainSignal.ServerInit — on the track within 10 m, `SetUpSignal` next `LateUpdate`
/// ([`frame`], or [`set_up_boot`] for the boot's); off track no light (already none).
#[crate::probe::hit(vector = server_init_vector)]
pub fn server_init(world: &mut World, e: Entity) {
    if !crate::deployable::ctx::is(world, e, "TrainSignal") {
        return;
    }
    let Some(tracks) = world.get_resource::<TrainTracks>() else { return };
    let pos = crate::entity::bounds::world_frame(world, e).0;
    if let Some((spline, dist)) = train_track::find_track_near(tracks, pos, 10.0) {
        world.entity_mut(e).insert(Signal { spline, dist, ..Default::default() });
    }
}

/// Over the bench's mid-ServerInit save: the base chain's `couldSaveOriginally = enableSaving`
/// (`lifecycle::server_init`) first.
fn server_init_vector(world: &mut World, v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
    use crate::vector::{Cx, FromProbe};
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    crate::persist::save_list::note_could_save(world, e);
    server_init(world, e);
    Ok(None)
}

/// `-transform.forward`, the signal's `askerForward`.
fn back(world: &World, e: Entity) -> Vec3 {
    let rot = crate::entity::bounds::world_frame(world, e).1;
    -u::rotate(rot, v3(0.0, 0.0, 1.0))
}

/// port: TrainSignal.IsForward
#[crate::probe::hit]
fn is_forward(world: &World, e: Entity) -> bool {
    let (Some(s), Some(t)) = (world.get::<Signal>(e), world.get_resource::<TrainTracks>()) else { return false };
    train_track::is_forward(t, s.spline, back(world, e), s.dist)
}

fn pending(world: &mut World) -> Vec<Entity> {
    let mut q = world.query::<(Entity, &Networkable, &Signal)>();
    let mut out: Vec<(u64, Entity)> = q.iter(world).filter(|(_, _, s)| !s.set_up).map(|(e, n, _)| (n.id.0, e)).collect();
    out.sort_unstable();
    out.into_iter().map(|(_, e)| e).collect()
}

/// The boot's signals' `SetUpSignal`, before lockstep's start list takes their refresh
/// ([`start_invoke`]); their `Invoke(SetUpSignal, 0)` ran during vanilla's boot.
pub fn set_up_boot(world: &mut World) {
    for e in pending(world) {
        set_up_signal(world, e);
    }
}

/// `SetUpSignal` of the signals spawned since, then their refresh invoke.
pub fn frame(world: &mut World) {
    for e in pending(world) {
        set_up_signal(world, e);
        if world.contains_resource::<InvokeHandler>() {
            invoke_randomized(world, e, REFRESH, REFRESH_INITIAL, REFRESH_REPEAT, REFRESH_RANDOM);
        } else {
            schedule(world, e, Invoke::TrainSignalRefresh, REFRESH_INITIAL);
        }
    }
}

/// A set-up signal's start-list row: `InvokeRandomized(RefreshLightState, 1, 1, 0.1)`.
pub fn start_invoke(world: &World, e: Entity) -> Option<(&'static str, f32, f32, f32)> {
    world.get::<Signal>(e).filter(|s| s.set_up).map(|_| (REFRESH, REFRESH_INITIAL, REFRESH_REPEAT, REFRESH_RANDOM))
}

/// port: TrainSignal.SetUpSignal — the sections and next signal, then a first refresh (the
/// repeat is the caller's).
#[crate::probe::hit]
fn set_up_signal(world: &mut World, e: Entity) {
    let Some(s) = world.get::<Signal>(e).cloned() else { return };
    let asker = back(world, e);
    let others: Vec<(Entity, usize, f32, bool)> = {
        let mut q = world.query::<(Entity, &Signal)>();
        let list: Vec<(Entity, usize, f32)> = q.iter(world).filter(|(o, _)| *o != e).map(|(o, x)| (o, x.spline, x.dist)).collect();
        list.into_iter().map(|(o, sp, d)| (o, sp, d, is_forward(world, o))).collect()
    };
    let mut sections = Vec::new();
    let mut next = None;
    let Some(tracks) = world.get_resource::<TrainTracks>() else { return };
    let mut on = |st: &mut SplineStep| process_spline_section(st, &others, &mut next, &mut sections);
    train_track::move_along_with(tracks, s.spline, s.dist, asker, LOOKAHEAD, &mut on);
    let id = |x: Entity| world.get::<Networkable>(x).map_or(0, |n| n.id.0);
    tracing::debug!(target: "rsf_server::vehicle::train", "signal {} on spline {} at {}: sections {sections:?}, next {:?}", id(e), s.spline, s.dist, next.map(id));
    if let Some(mut s) = world.get_mut::<Signal>(e) {
        s.sections = sections;
        s.next = next;
        s.set_up = true;
    }
    refresh_light_state(world, e);
}

/// port: TrainSignal.ProcessSplineSection — the nearest signal facing the walk on this spline at
/// least 5 m on ends it (and is `nextSignal`); the covered stretch is one of `ourSplines`.
#[crate::probe::hit]
fn process_spline_section(st: &mut SplineStep, others: &[(Entity, usize, f32, bool)], next: &mut Option<Entity>, sections: &mut Vec<(usize, f32, f32)>) {
    let start = st.from;
    let (lo, hi, forward) = if st.to < st.from { (st.to, st.from, false) } else { (st.from, st.to, true) };
    let mut best: Option<(Entity, f32)> = None;
    for &(o, spline, dist, o_fwd) in others {
        if spline != st.spline || o_fwd != forward || dist < lo || dist > hi {
            continue;
        }
        let gap = (dist - start).abs();
        if st.total + gap >= MIN_GAP && best.is_none_or(|b| gap < (b.1 - start).abs()) {
            best = Some((o, dist));
        }
    }
    if let Some((o, dist)) = best {
        st.to = dist;
        *next = Some(o);
    }
    let a = st.from.mono_clamp(0.0, st.length);
    let b = st.to.mono_clamp(0.0, st.length);
    if b < a {
        sections.push((st.spline, b, a));
    } else if b > a {
        sections.push((st.spline, a, b));
    }
}

/// port: TrainSignal.RefreshLightState — red while a track user's front wheel is on a section,
/// yellow before a red next signal, else green (only on the second green in a row).
#[crate::probe::hit]
pub fn refresh_light_state(world: &mut World, e: Entity) {
    let Some(s) = world.get::<Signal>(e).cloned() else { return };
    let next_red = s.next.and_then(|n| world.get::<Signal>(n)).is_some_and(|n| n.light == Light::Red);
    let target = if has_occupant(world, e) {
        Light::Red
    } else if next_red {
        Light::Yellow
    } else {
        Light::Green
    };
    if target != Light::Green || s.prev_target == Light::Green {
        set_light_state(world, e, target);
    }
    if let Some(mut s) = world.get_mut::<Signal>(e) {
        s.prev_target = target;
    }
}

/// port: TrainSignal.HasOccupant
#[crate::probe::hit]
fn has_occupant(world: &mut World, e: Entity) -> bool {
    let Some(s) = world.get::<Signal>(e).cloned() else { return false };
    if super::train_phantom::occupied(world, e) {
        return true;
    }
    let mut q = world.query::<&TrackUser>();
    let users: Vec<TrackUser> = q.iter(world).copied().collect();
    s.sections.iter().any(|&(spline, a, b)| users.iter().any(|u| u.spline == spline && u.dist >= a && u.dist <= b))
}

/// port: TrainSignal.SetLightState — one flag per light, `SendNetworkUpdate_Flags` on a change.
#[crate::probe::hit]
fn set_light_state(world: &mut World, e: Entity, new_state: Light) {
    let light = new_state;
    let Some(mut s) = world.get_mut::<Signal>(e) else { return };
    if s.light == light {
        return;
    }
    s.light = light;
    let mut changed = false;
    for (flag, on) in [(RESERVED1, light == Light::Red), (RESERVED2, light == Light::Yellow), (RESERVED3, light == Light::Green)] {
        changed |= flags::set_local(world, e, flag, on);
    }
    if changed {
        let f = flags::get(world, e);
        crate::guns::broadcast::send_flags(world, e, f);
    }
}

/// Ours' timer off lockstep: the repeat's jitter, then the refresh.
pub fn refresh_timer(world: &mut World, e: Entity) {
    let jitter = crate::rand::range(world, REFRESH, -REFRESH_RANDOM, REFRESH_RANDOM);
    schedule(world, e, Invoke::TrainSignalRefresh, REFRESH_REPEAT + jitter);
    refresh_light_state(world, e);
}
