//! A moving player who leaves falls asleep at `estimatedVelocity.y` (`BasePlayer.SetServerFall`): ticks that arrive bunched
//! must not make that a deadly speed. Run on the live loop, packet by packet, to the end of a real disconnect or kick.

use std::time::Duration;

use bevy_ecs::entity::Entity;
use rsf_net::TickStream;

use super::ballista_fixture::Bal;
use super::harness::*;
use crate::entity::Transform;
use crate::entity::player::{Player, flags};
use crate::math::Vec3;
use crate::net::{ConnId, NetCommand, NetEvent};

const TICK: Duration = Duration::from_millis(31);
/// A bunched tick's distance to the one before it.
const BUNCHED: Duration = Duration::from_micros(600);

struct Live {
    h: Harness,
    waiting: Vec<NetEvent>,
    out: Vec<NetCommand>,
}

impl Live {
    fn new(h: Harness) -> Self {
        Self { h, waiting: Vec::new(), out: Vec::new() }
    }

    /// The frames up to `at` (none past it).
    fn run_to(&mut self, at: Duration) {
        while self.h.sim.next_frame() <= at {
            let frame = self.h.sim.next_frame();
            self.out.extend(self.h.sim.live_frame(frame, &mut self.waiting).unwrap());
        }
        self.h.now = at;
    }

    /// `ev` arrives `after` the last arrival.
    fn arrive(&mut self, after: Duration, ev: NetEvent) {
        self.run_to(self.h.now + after);
        self.waiting.push(ev);
        self.out.extend(self.h.sim.live_frame(self.h.now, &mut self.waiting).unwrap_or_default());
    }

    /// Just past a frame, so that what arrives within the next 2 ms shares the following one.
    fn past_a_frame(&mut self, after: Duration) {
        self.run_to(self.h.now + after);
        self.run_to(self.h.sim.next_frame() + Duration::from_micros(100));
    }
}

fn message(data: Vec<u8>) -> NetEvent {
    NetEvent::Message { conn: ConnId(1), data: data.into() }
}

fn leaves() -> NetEvent {
    NetEvent::Disconnected { conn: ConnId(1), reason: "ClientClosed".into() }
}

fn the_player(h: &mut Harness) -> Entity {
    let w = h.sim.world_mut();
    w.query::<(Entity, &Player)>().iter(w).find(|(_, p)| p.owner == Some(ConnId(1))).unwrap().0
}

/// Health lost by a player who moves `step` per 31 ms tick, whose last three ticks come bunched and who then goes by `last`.
fn lost_leaving(step: Vec3, last: NetEvent) -> f32 {
    let mut h = Harness::new();
    h.join(1, 11);
    let e = the_player(&mut h);
    let mut at = h.sim.world().get::<Transform>(e).unwrap().position;
    let mut s: TickStream = h.wake(1, at).0;
    let before = h.sim.world().get::<Player>(e).unwrap().health;
    let mut l = Live::new(h);
    let mut next = |s: &mut TickStream| {
        at = Vec3 { x: at.x + step.x, y: at.y + step.y, z: at.z + step.z };
        message(tick(s, at, Vec3::ZERO))
    };
    for _ in 0..8 {
        l.arrive(TICK, next(&mut s));
    }
    l.past_a_frame(TICK * 3);
    l.arrive(Duration::ZERO, next(&mut s));
    l.arrive(BUNCHED, next(&mut s));
    l.arrive(BUNCHED, next(&mut s));
    l.arrive(Duration::from_millis(20), last);
    l.run_to(l.h.now + Duration::from_millis(500));
    let w = l.h.sim.world();
    // a dead sleeper leaves only its corpse
    let Some(p) = w.get::<Player>(e) else { return before };
    assert!(p.owner.is_none(), "gone");
    assert!(p.has(flags::SLEEPING), "asleep, not dead");
    before - w.get::<Player>(e).unwrap().health
}

fn assert_unhurt(what: &str, step: Vec3) {
    // the second Ready of a joined client is a real kick: "Invalid connection state"
    for (how, last) in [("disconnected", leaves()), ("kicked", message(ready()))] {
        let lost = lost_leaving(step, last);
        assert!(lost.abs() < 0.5, "{what}, {how}: lost {lost}");
    }
}

fn step(x: f32, y: f32) -> Vec3 {
    Vec3 { x, y, z: 0.0 }
}

#[test]
fn a_walker_who_leaves_downhill_lives() {
    assert_unhurt("walking on the flat", step(0.09, 0.0));
    assert_unhurt("walking downhill", step(0.08, -0.03));
    assert_unhurt("running downhill", step(0.15, -0.08));
}

#[test]
fn a_jumper_who_leaves_on_the_way_down_lives() {
    assert_unhurt("jumping", step(0.09, -0.15));
}

#[test]
fn a_faller_who_leaves_below_the_damage_speed_lives() {
    assert_unhurt("falling at 10 m/s", step(0.0, -0.31));
}

#[test]
fn a_swimmer_who_leaves_while_diving_lives() {
    assert_unhurt("diving", step(0.03, -0.06));
}

#[test]
fn a_rider_who_leaves_lives() {
    let mut b = Bal::new();
    b.mount();
    assert!(b.mounted());
    let e = the_player(&mut b.h);
    let at = b.h.sim.world().get::<Transform>(e).unwrap().position;
    let before = b.h.sim.world().get::<Player>(e).unwrap().health;
    let mut s = std::mem::take(&mut b.s);
    let mut l = Live::new(b.h);
    l.past_a_frame(TICK);
    for i in 1..4 {
        let down = Vec3 { y: at.y - 0.3 * i as f32, ..at };
        l.arrive(BUNCHED, message(tick(&mut s, down, Vec3::ZERO)));
    }
    l.arrive(Duration::from_millis(20), leaves());
    l.run_to(l.h.now + Duration::from_millis(500));
    let lost = before - l.h.sim.world().get::<Player>(e).unwrap().health;
    assert!(lost.abs() < 0.5, "lost {lost}");
}

#[test]
fn packets_between_two_frames_wait_for_the_later_one() {
    let mut l = Live::new(Harness::new());
    l.past_a_frame(TICK);
    let frame = |l: &Live| l.h.sim.world().resource::<crate::sim::SimTime>().frame;
    let before = frame(&l);
    l.arrive(BUNCHED, message(vec![]));
    l.arrive(BUNCHED, message(vec![]));
    assert_eq!((frame(&l), l.waiting.len()), (before, 2));
    let next = l.h.sim.next_frame();
    l.run_to(next);
    assert_eq!((frame(&l), l.waiting.len()), (before + 1, 0));
}
