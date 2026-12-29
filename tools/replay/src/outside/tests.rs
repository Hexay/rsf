use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use capdiff::names::Names;
use capdiff::session::{Pkt, Session};
use rsf_net::{Direction, EntityFlags, Packet, RpcMessage};

use super::gather::Side;
use super::*;
use crate::align::{Sides, life_report};
use crate::client::{Outcome, Sent};
use crate::plan::{Life, Plan};

const OWN: u64 = 1;
const DOOR: u64 = 50;
const LAMP: u64 = 60;
const FINISH: u32 = 1;
const USE: u32 = 2;
const RING: u32 = 3;

fn names() -> Names {
    Names::from_pairs([(FINISH, "finishloading"), (USE, "use"), (RING, "ring")].map(|(i, n)| (i, n.to_owned())))
}

fn pairs() -> Pairs {
    Pairs::from_net(HashMap::new(), HashSet::from([DOOR, LAMP]))
}

fn pkt(t: f64, dir: Direction, label: &str, p: Packet) -> Pkt {
    Pkt { t, dir, ty: "x".into(), len: 0, raw: Vec::new(), decoded: Some(Arc::new(p)), shared: false, label: label.into(), unheard: false, frame_t: None, frame_time: None, frame_stamped: false, send_time: None, conn: 9 }
}

fn rpc(t: f64, dir: Direction, name_id: u32, entity: u64) -> Pkt {
    let label = if name_id == FINISH { "out RPCMessage finishloading(own)" } else { "" };
    pkt(t, dir, label, Packet::RpcMessage(Box::new(RpcMessage { entity, name_id, args: Vec::new() })))
}

fn ring(t: f64, entity: u64) -> Pkt {
    rpc(t, Direction::ServerToClient, RING, entity)
}

fn flags(t: f64, id: u64) -> Pkt {
    pkt(t, Direction::ServerToClient, "", Packet::EntityFlags(Box::new(EntityFlags { id, flags: 0 })))
}

/// The client uses each entity at its time; the server answers `van` and `ours`.
fn report(uses: &[(f64, u64)], van: Vec<Pkt>, ours: Vec<Pkt>) -> (crate::align::LifeReport, Found) {
    let session = |server: Vec<Pkt>| {
        let mut packets = vec![rpc(0.0, Direction::ServerToClient, FINISH, OWN)];
        packets.extend(uses.iter().map(|&(t, e)| rpc(t, Direction::ClientToServer, USE, e)));
        packets.extend(server);
        packets.sort_by(|a, b| a.t.total_cmp(&b.t));
        Session { conn: 9, start: 100.0, userid: 7, own_id: Some(OWN), packets, notes: Vec::new() }
    };
    let life = Life { index: 1, spawn: [0.0; 3], yaw: 0.0, finish_loading: 0.0, end: 60.0, end_reason: "window end", dead: false };
    let plan = Plan { session: session(van), ready: 0.0, join: Vec::new(), lives: Vec::new() };
    let sent = plan.session.packets.iter().enumerate().filter(|(_, p)| p.dir == Direction::ClientToServer);
    let sent = sent.map(|(index, p)| Sent { index, at: 100.0 + p.t }).collect();
    let out = Outcome { sent, kicked: None, remap: Default::default(), errors: Vec::new() };
    let (names, ours) = (names(), session(ours));
    let sides = Sides { plan: &plan, ours: &ours, names: &names, logs: &[], allow: &Default::default(), ours_start: None, console: false };
    let r = life_report(&sides, &life, &out, None).unwrap_or_else(|e| panic!("{e}"));
    let found = judge(&[Member::of(9, &r)], &pairs()).remove(0);
    (r, found)
}

fn only(f: &Found, row: Row) -> Two {
    f.rows.get(&row).map_or([0, 0], |c| c.only)
}

/// The first line's command: label, connection, action, whole seconds before it.
fn last(f: &Found) -> Option<(&str, u64, usize, f64)> {
    let l = f.lines.first()?.last.as_ref()?;
    Some((&l.label, l.conn, l.n, l.age.round()))
}

#[test]
fn a_late_packet_ours_never_sends_is_listed_and_fails_no_action() {
    let (r, f) = report(&[(1.0, DOOR)], vec![ring(1.1, DOOR), ring(7.0, DOOR)], vec![ring(1.1, DOOR)]);
    assert!(!r.actions[0].differs() && r.first_divergence.is_none());
    assert_eq!(only(&f, Row::Linked), [1, 0]);
    let l = &f.lines[0];
    assert_eq!((l.only, l.kind.as_str(), l.entity), ("vanilla", "rpc ring", DOOR));
    assert_eq!(last(&f), Some(("rpc use", 9, 1, 6.0)));
}

#[test]
fn flags_and_updates_skipped_inside_another_targets_window_are_seen() {
    let (r, f) = report(&[(1.0, DOOR), (5.0, LAMP)], vec![flags(5.2, DOOR)], Vec::new());
    assert!(r.actions.iter().all(|a| !a.differs()));
    assert_eq!(only(&f, Row::Linked), [1, 0]);
    assert_eq!(f.lines[0].last.as_ref().map(|l| l.n), Some(1), "the door's command, not the lamp's");
}

#[test]
fn a_judged_packet_is_not_counted_again() {
    let (r, f) = report(&[(1.0, DOOR)], vec![ring(1.1, DOOR)], Vec::new());
    assert!(r.actions[0].differs());
    assert!(f.rows.values().all(|c| c.only == [0, 0]), "{:?}", f.rows);
}

#[test]
fn a_counterpart_past_the_next_action_or_the_windows_end_is_shifted_not_equal() {
    let (_, f) = report(&[(1.0, DOOR), (9.0, LAMP)], vec![flags(8.9, DOOR)], vec![flags(9.1, DOOR)]);
    assert_eq!(f.rows[&Row::Linked], Counts { sent: [1, 1], shifted: [1, 1], ..Counts::default() });
    let (r, f) = report(&[(1.0, DOOR)], vec![ring(2.4, DOOR)], vec![ring(2.6, DOOR)]);
    assert!(r.actions[0].differs(), "the window still judges its half");
    assert_eq!(f.rows[&Row::Linked], Counts { sent: [0, 1], shifted: [0, 1], ..Counts::default() });
}

#[test]
fn a_counterpart_two_actions_on_is_a_difference_on_both_sides() {
    let uses = [(1.0, DOOR), (9.0, LAMP), (10.0, LAMP)];
    let (_, f) = report(&uses, vec![flags(8.9, DOOR)], vec![flags(10.1, DOOR)]);
    assert_eq!(only(&f, Row::Linked), [1, 1]);
}

#[test]
fn an_equal_run_has_no_difference_and_an_unknown_entity_is_its_own_number() {
    let late = || vec![ring(8.0, DOOR), ring(8.5, DOOR), flags(9.0, 777)];
    let (_, f) = report(&[(1.0, DOOR)], late(), late());
    assert_eq!(f.rows[&Row::Linked], Counts { sent: [2, 2], ..Counts::default() });
    assert_eq!(f.rows[&Row::Other], Counts { sent: [1, 1], unpaired: [1, 1], ..Counts::default() });
    assert!(f.lines.is_empty());
}

#[test]
fn a_command_on_entity_0_links_nothing() {
    let (_, f) = report(&[(1.0, 0)], vec![ring(9.0, 0)], Vec::new());
    assert_eq!((only(&f, Row::NoEntity), only(&f, Row::Linked)), ([1, 0], [0, 0]));
}

#[test]
fn another_connections_command_links_what_this_one_is_sent() {
    let ev = |t: f64, id: u64| Ev { t, kind: 0, id, class: gather::Class::Open, stretch: 1, unlisted: false };
    let side = |own: u64, origin: f64, evs: Vec<Ev>| Side { own: Some(own), origin, evs };
    let actor = Raw { sides: [side(1, 100.0, Vec::new()), side(2, 500.0, Vec::new())], kinds: Vec::new() };
    let viewer = Raw { sides: [side(3, 110.0, vec![ev(5.0, DOOR), ev(0.5, LAMP)]), side(4, 510.0, Vec::new())], kinds: vec!["syncvar".into()] };
    let members = [
        Member { conn: 1, raw: &actor, commands: vec![Command { n: 4, label: "rpc length", target: Some(DOOR), t: [12.0, 12.0] }] },
        Member { conn: 2, raw: &viewer, commands: Vec::new() },
    ];
    let f = &judge(&members, &pairs())[1];
    assert_eq!((only(f, Row::Linked), only(f, Row::Other)), ([1, 0], [1, 0]));
    assert_eq!(last(f), Some(("rpc length", 1, 4, 3.0)), "clocks differ per connection");
}
