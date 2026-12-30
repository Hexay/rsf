//! `RidableHorse.SERVER_Lead` as a client sends it, and what the fixed step does with the leader.

use std::time::Duration;

use rsf_net::Packet;

use super::harness::packets;
use super::horse_claim::{SINGLE, START_LEADING, STOP_LEADING, Stable};
use super::metabolism_fixture::{give, rpc};
use crate::base::flags::{self, RESERVED2, RESERVED14, RESERVED16};
use crate::entity::player::{Player, life};
use crate::entity::{Networkable, Transform};
use crate::modifiers::{PlayerModifiers, Type};
use crate::net::NetCommand;
use crate::vehicle::engine::Engine;
use crate::vehicle::horse_lead::SERVER_LEAD;

const STEP: Duration = Duration::from_millis(100);

fn lead(s: &mut Stable, on: bool) -> Vec<NetCommand> {
    let id = s.h.sim.world().get::<Networkable>(s.horse).unwrap().id.0;
    // CallsPerSecond(1) averages over the last two windows
    s.h.advance(Duration::from_millis(2100));
    s.h.send(1, rpc(id, SERVER_LEAD, vec![u8::from(on)]))
}

fn led(s: &Stable) -> bool {
    flags::has(s.h.sim.world(), s.horse, RESERVED16)
}

fn calls(out: &[NetCommand]) -> Vec<u32> {
    let of = |p: &Packet| if let Packet::RpcMessage(r) = p { Some(r.name_id) } else { None };
    packets(out, 1).iter().filter_map(of).filter(|n| [START_LEADING, STOP_LEADING].contains(n)).collect()
}

/// `playerLeadingId` of the last horse sent.
fn sent_leader(s: &Stable, out: &[NetCommand]) -> Option<u64> {
    let id = s.h.sim.world().get::<Networkable>(s.horse).unwrap().id.0;
    let of = |p: &Packet| if let Packet::Entities(e) = p { Some(e.entity.clone()) } else { None };
    let mine = packets(out, 1).iter().filter_map(of).rfind(|e| e.base_networkable.as_ref().is_some_and(|b| b.uid.0 == id))?;
    Some(mine.horse?.player_leading_id.0)
}

fn slowed(s: &Stable) -> Option<f32> {
    let m = s.h.sim.world().get::<PlayerModifiers>(s.me)?;
    (!m.all.is_empty()).then(|| m.get_value(Type::MOVE_SPEED, f32::NAN))
}

/// The leader steps back from the horse by `d` metres.
fn back(s: &mut Stable, d: f32) -> Vec<NetCommand> {
    let w = s.h.sim.world_mut();
    let horse = w.get::<Transform>(s.horse).unwrap().position;
    let mut t = w.get_mut::<Transform>(s.me).unwrap();
    let (x, z) = (t.position.x - horse.x, t.position.z - horse.z);
    let len = x.hypot(z);
    t.position.x += x / len * d;
    t.position.z += z / len * d;
    s.h.advance(STEP)
}

#[test]
fn a_player_beside_the_horse_leads_it_and_lets_go() {
    let mut s = Stable::new();
    let me = s.h.sim.world().get::<Networkable>(s.me).unwrap().id.0;
    let out = lead(&mut s, true);
    assert!(led(&s));
    assert_eq!((calls(&out), sent_leader(&s, &out), slowed(&s)), (vec![START_LEADING], Some(me), Some(0.0)));
    let again = lead(&mut s, true);
    assert_eq!((led(&s), calls(&again)), (true, vec![]));
    let out = lead(&mut s, false);
    assert!(!led(&s));
    assert_eq!((calls(&out), sent_leader(&s, &out), slowed(&s)), (vec![STOP_LEADING], Some(0), None));
}

/// tapclock-loottags-s22 #72: a recording's pinned step right after the lead is SetLeading's
/// SendNetworkUpdateImmediate, not a second send.
#[test]
fn a_pinned_step_right_after_the_lead_is_its_own_snapshot() {
    use crate::vehicle::track_sends::{OwnSend, step_send};
    let mut s = Stable::new();
    let id = |e| s.h.sim.world().get::<Networkable>(e).unwrap().id.0;
    let (me, horse) = (id(s.me), id(s.horse));
    s.h.advance(Duration::from_millis(2100));
    s.h.advance_updates();
    s.h.sim.world_mut().entity_mut(s.horse).insert(OwnSend::default());
    let out = s.h.send(1, rpc(horse, SERVER_LEAD, vec![1]));
    assert_eq!(sent_leader(&s, &out), Some(me));
    let mut step = || {
        step_send(s.h.sim.world_mut(), s.horse, 0);
        // a queued update leaves with the player's next batch
        let out: Vec<_> = (0..10).flat_map(|_| s.h.advance(STEP)).collect();
        sent_leader(&s, &out)
    };
    assert_eq!([step(), step()], [None, Some(me)], "the delivery, then a step of its own");
}

#[test]
fn a_lead_is_refused_too_far_for_sale_or_towing() {
    let mut s = Stable::new();
    back(&mut s, 0.6);
    lead(&mut s, true);
    assert!(!led(&s), "2.6 m from the mount anchor");
    for flag in [RESERVED2, RESERVED14] {
        let mut s = Stable::new();
        flags::set_local(s.h.sim.world_mut(), s.horse, flag, true);
        lead(&mut s, true);
        assert!(!led(&s));
    }
}

#[test]
fn a_leader_walking_off_is_slowed_and_past_7_m_lets_go() {
    let mut s = Stable::new();
    lead(&mut s, true);
    back(&mut s, 3.5);
    let v = slowed(&s).unwrap();
    assert!(led(&s) && v < 0.0, "{v}");
    let out = back(&mut s, 5.0);
    assert_eq!((led(&s), calls(&out), slowed(&s)), (false, vec![STOP_LEADING], None));
}

#[test]
fn a_dead_leader_ends_the_lead() {
    let mut s = Stable::new();
    lead(&mut s, true);
    s.h.sim.world_mut().get_mut::<Player>(s.me).unwrap().lifestate = life::DEAD;
    let out = s.h.advance(STEP);
    assert_eq!((led(&s), calls(&out)), (false, vec![STOP_LEADING]));
}

/// `GetSteerInput`: towards the leader's side, held for 0.3 s. (The throttle says nothing here: without
/// ground under it the horse walks on.)
#[test]
fn a_led_horse_turns_to_its_leader() {
    let mut s = Stable::new();
    lead(&mut s, true);
    s.h.advance(Duration::from_millis(400));
    let mut beside = |x: f32, wait: u64| {
        let w = s.h.sim.world_mut();
        let (pos, rot) = crate::entity::bounds::world_frame(w, s.horse);
        let d = rot.rotate(rsf_physics::v3(x, 0.0, 0.1));
        w.get_mut::<Transform>(s.me).unwrap().position = crate::math::Vec3::new(pos.x + d.x, pos.y, pos.z + d.z);
        s.h.advance(Duration::from_millis(wait));
        s.h.sim.world().get::<Engine>(s.horse).unwrap().0.horse.steer
    };
    assert_eq!([beside(2.0, 100), beside(-2.0, 100), beside(-2.0, 400)], [1.0, 1.0, -1.0]);
}

#[test]
fn getting_on_a_led_horse_ends_the_lead() {
    let mut s = Stable::new();
    give(&mut s.h, 1, SINGLE, 1);
    lead(&mut s, true);
    flags::set_local(s.h.sim.world_mut(), s.horse, RESERVED2, true);
    let out = s.claim(SINGLE);
    assert_eq!((led(&s), calls(&out)), (false, vec![STOP_LEADING]));
}
