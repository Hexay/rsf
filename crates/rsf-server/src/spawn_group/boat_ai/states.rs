//! BoatAI's state machine: the cached state objects (`SetupStateCache`) keep their fields across
//! switches, and an `Update` runs on after it switched away (Wander's `CheckLeaveState`).

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::context::distance_2d;
use super::{Brain, pose, target};
use crate::math::unity;
use crate::rand;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Idle,
    Wander,
    Wait,
    Seek,
    DriveBy,
    Ram,
    Orbit,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Wander {
    angle: f32,
    target_angle: f32,
    angle_changed: f32,
    macro_target: Vec3,
    new_target: f32,
    next_macro: f32,
    in_deep_sea: bool,
    entered: f32,
    time_to_wait: f32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Wait {
    entered: f32,
    time_to_wait: f32,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Orbit {
    percent: f32,
    point: Vec3,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct States {
    pub current: Option<State>,
    wander: Wander,
    wait: Wait,
    been_close: bool,
    orbit: Orbit,
}

fn now(world: &World) -> f32 {
    crate::determinism::start::time(world)
}

/// port: BoatAI.SwitchState
#[crate::probe::hit]
pub fn switch(world: &mut World, boat: Entity, b: &mut Brain, to: State) {
    if b.states.current == Some(State::Wander) {
        b.states.wander.macro_target = Vec3::ZERO;
    }
    b.states.current = Some(to);
    enter(world, boat, b, to);
}

/// port: BoatAI.ExitState
#[crate::probe::hit]
pub fn exit_state(b: &mut Brain) {
    if b.states.current.take() == Some(State::Wander) {
        b.states.wander.macro_target = Vec3::ZERO;
    }
}

fn enter(world: &mut World, boat: Entity, b: &mut Brain, s: State) {
    let t = now(world);
    match s {
        State::Idle => {
            super::start_engine(world, boat);
            switch(world, boat, b, State::Wander);
        }
        State::Wait => b.states.wait = Wait { entered: t, time_to_wait: rand::range(world, "WaitState.Enter", 10.0, 60.0) },
        State::Wander => wander_enter(world, boat, b, t),
        State::DriveBy => b.states.been_close = false,
        State::Orbit => {
            b.states.orbit.percent = 0.0;
            let a = rand::range(world, "OrbitState.GetRandomPointOnCircle", 0.0, std::f32::consts::TAU);
            b.states.orbit.point = point_on_circle(b.protection.0, 80.0, a);
        }
        State::Seek | State::Ram => {}
    }
}

/// port: WanderState.Enter
#[crate::probe::hit]
fn wander_enter(world: &mut World, boat: Entity, b: &mut Brain, t: f32) {
    let w = &mut b.states.wander;
    w.entered = t;
    w.time_to_wait = rand::range(world, "WanderState.Enter", 120.0, 320.0);
    w.angle = rand::range(world, "WanderState.Enter", -5.0, 5.0);
    w.target_angle = w.angle;
    w.angle_changed = t;
    w.next_macro = rand::range(world, "WanderState.Enter", 60.0, 150.0);
    w.new_target = t - (w.next_macro + 1.0);
    if crate::deep_sea::server_instance(world) {
        w.in_deep_sea = crate::events::heli::targets::in_deep_sea(pose(world, boat).0);
    }
}

/// `_currentState?.Update(ctx, this, delta)`.
pub fn update(world: &mut World, boat: Entity, b: &mut Brain, delta: f32) {
    match b.states.current {
        Some(State::Wander) => wander_update(world, boat, b, delta),
        Some(State::Wait) => {
            if now(world) - b.states.wait.entered >= b.states.wait.time_to_wait {
                switch(world, boat, b, State::Wander);
            }
        }
        Some(State::Seek) => seek_update(world, boat, b),
        Some(State::DriveBy) => drive_by_update(world, boat, b),
        Some(State::Ram) => ram_update(world, boat, b),
        Some(State::Orbit) => orbit_update(world, boat, b),
        Some(State::Idle) | None => {}
    }
}

/// port: WanderState.Update (with CheckLeaveState and PickNewMacroTarget)
#[crate::probe::hit]
fn wander_update(world: &mut World, boat: Entity, b: &mut Brain, delta: f32) {
    let t = now(world);
    if t - b.states.wander.entered >= b.states.wander.time_to_wait {
        switch(world, boat, b, State::Wait);
    }
    if b.has_protection() {
        switch(world, boat, b, State::Orbit);
    }
    super::coordination::maintain_cohesion(world, boat, b);
    if t - b.states.wander.new_target > b.states.wander.next_macro {
        pick_macro_target(world, boat, b);
    }
    let w = &mut b.states.wander;
    if t - w.angle_changed > 0.5 {
        w.target_angle = rand::range(world, "WanderState.Update", -5.0, 5.0);
        w.angle_changed = t;
    }
    w.angle = crate::math::mathf::lerp(w.angle, w.target_angle, delta * 0.5);
    let (pos, rot) = pose(world, boat);
    let fwd = unity::rotate(rot, unity::FORWARD);
    let wander = unity::rotate(unity::angle_axis(w.angle, Vec3::UP), fwd);
    let macro_target = w.macro_target;
    if macro_target != Vec3::ZERO {
        let mut to = macro_target - pos;
        to.y = 0.0;
        if unity::sqr_magnitude(to) > 100.0 {
            b.ctx.interest(unity::normalized_v(to), 0.3, 1);
        }
    }
    b.ctx.interest(wander, 0.15, 2);
    if b.states.wander.in_deep_sea && crate::deep_sea::server_instance(world) {
        pull(b, wander, v3(-5900.0, 0.0, 0.0) - pos, 3000.0);
    }
    if b.has_protection() {
        pull(b, wander, b.protection.0 - pos, 20.0);
    }
    let m = b.states.wander.macro_target;
    if m != Vec3::ZERO && distance_2d(pos, m) < 25.0 {
        pick_macro_target(world, boat, b);
    }
}

/// Wander's pull back towards a centre `to` farther than `start`.
fn pull(b: &mut Brain, wander: Vec3, mut to: Vec3, start: f32) {
    to.y = 0.0;
    if unity::magnitude(to) > start {
        // Vector3.Lerp
        let dir = wander + (unity::normalized_v(to) - wander) * 0.75;
        b.ctx.interest(dir, 0.5, 0);
    }
}

/// port: WanderState.PickNewMacroTarget
#[crate::probe::hit]
fn pick_macro_target(world: &mut World, boat: Entity, b: &mut Brain) {
    b.states.wander.new_target = now(world);
    b.states.wander.next_macro = rand::range(world, "WanderState.PickNewMacroTarget", 60.0, 150.0);
    let (pos, rot) = pose(world, boat);
    let site = "WanderState.PickNewMacroTarget";
    b.states.wander.macro_target = if b.has_protection() {
        let (c, r) = b.protection;
        let x = rand::range(world, site, -r, r);
        let z = rand::range(world, site, -r, r);
        c + v3(x, 0.0, z)
    } else if !crate::deep_sea::server_instance(world) {
        pos + unity::rotate(rot, unity::FORWARD) * 100.0
    } else {
        let x = rand::range(world, site, -7900.0, -3900.0);
        let z = rand::range(world, site, -2000.0, 2000.0);
        v3(x, pos.y, z)
    };
}

/// port: SeekState.Update
#[crate::probe::hit]
fn seek_update(world: &mut World, boat: Entity, b: &mut Brain) {
    let Some(t) = b.target.clone() else { return switch(world, boat, b, State::Wander) };
    let Some(at) = t.position(world, boat) else {
        target::clear(world, boat, b);
        return switch(world, boat, b, State::Wander);
    };
    let pos = pose(world, boat).0;
    if t.is_reached(pos) {
        target::clear(world, boat, b);
        return switch(world, boat, b, State::Wander);
    }
    let mut dir = unity::normalized_v(at - pos);
    dir.y = 0.0;
    b.ctx.interest(dir, 1.0, 5);
}

/// port: DriveByState.Update
#[crate::probe::hit]
fn drive_by_update(world: &mut World, boat: Entity, b: &mut Brain) {
    let Some(target::Target::Player { ply, .. }) = b.target.clone() else { return switch(world, boat, b, State::Wander) };
    if b.target.as_ref().and_then(|t| t.position(world, boat)).is_none() {
        return;
    }
    let (pos, rot) = pose(world, boat);
    let fwd = unity::rotate(rot, unity::FORWARD);
    let p = pose(world, ply).0;
    let to = p - pos;
    let n = unity::normalized_v(to);
    let ahead = p + n * 15.0;
    let side = unity::normalized_v(Vec3::UP.cross(n));
    let side = if unity::dot_v(fwd, side) > 0.0 { side } else { -side } * 25.0;
    let aim = ahead + side;
    let mut dir = unity::normalized_v(aim - pos);
    dir.y = 0.0;
    b.ctx.interest(dir, 1.0, 2);
    let d = distance_2d(pos, aim);
    if b.states.been_close {
        if unity::dot_v(fwd, unity::normalized_v(to)) < 0.0 || d > 20.0 {
            switch(world, boat, b, State::Seek);
        }
    } else if d < 10.0 {
        b.states.been_close = true;
    }
}

/// port: RamState.Update
#[crate::probe::hit]
fn ram_update(world: &mut World, boat: Entity, b: &mut Brain) {
    let (pos, rot) = pose(world, boat);
    let player = matches!(b.target, Some(target::Target::Player { .. }));
    let far = player && target::valid(world, boat, b) && b.target.clone().and_then(|t| t.position(world, boat)).is_some_and(|a| (a.y - pos.y).abs() > 15.0);
    let at = if player { b.target.clone().and_then(|t| t.position(world, boat)) } else { None };
    if !player || far {
        return switch(world, boat, b, State::Seek);
    }
    let Some(at) = at else { return };
    let to = at - pos;
    let mut dir = unity::normalized_v(to);
    dir.y = 0.0;
    b.ctx.interest(dir, 1.0, 0);
    if distance_2d(pos, at) < 2.0 && unity::dot_v(unity::rotate(rot, unity::FORWARD), to) < 0.0 {
        switch(world, boat, b, State::Seek);
    }
}

/// port: OrbitState.Update
#[crate::probe::hit]
fn orbit_update(world: &mut World, boat: Entity, b: &mut Brain) {
    if !b.has_protection() {
        switch(world, boat, b, State::Wander);
    }
    let pos = pose(world, boat).0;
    let o = &mut b.states.orbit;
    if unity::magnitude(pos - o.point) < 60.0 {
        o.percent += 1.0 / 45.0;
        if o.percent > 1.0 {
            o.percent -= 1.0;
        }
        o.point = point_on_circle(b.protection.0, 80.0, o.percent * std::f32::consts::TAU);
    }
    let dir = unity::normalized_v(b.states.orbit.point - pos);
    b.ctx.interest(dir, 0.5, 2);
}

/// port: OrbitState.GetPointOnCircle
#[crate::probe::hit]
fn point_on_circle(centre: Vec3, radius: f32, rad_angle: f32) -> Vec3 {
    let x = crate::math::mathf::cos(rad_angle) * radius;
    let z = crate::math::mathf::sin(rad_angle) * radius;
    centre + v3(x, 0.0, z)
}
