use super::super::parting::{Judged, diverge};
use super::*;

fn send(f: i64, h: &str, ent: Option<u64>, seen: Option<Seen>) -> Msg {
    Msg { f, ty: 145, len: 5, h: format!("{h:0<16}"), rpc: None, ent, seen }
}

fn snapshot(f: i64, e: u64, s: Snap) -> Msg {
    send(f, &format!("{e:04}x"),Some(e), Some(Seen::Snapshot(s)))
}

/// A thread-pool snapshot of entity `e`.
fn u(e: u64) -> Msg {
    snapshot(5, e, Snap { group: 7, unordered: true, ..Snap::default() })
}

fn child(e: u64, parent: u64) -> Msg {
    snapshot(5, e, Snap { group: 7, unordered: true, parent: Some(parent), ..Snap::default() })
}

/// The main thread's snapshot of entity `e`.
fn o(e: u64) -> Msg {
    snapshot(5, e, Snap { group: 7, ..Snap::default() })
}

fn enter() -> Msg {
    send(5, "enter", None, Some(Seen::GroupEnter(7)))
}

fn other(h: &str) -> Msg {
    send(5, h, None, None)
}

fn judged(van: &[Msg], ours: &[Msg]) -> Judged {
    let mut van = vec![van.to_vec()];
    mark_queued(&mut van[0], &HashSet::new());
    diverge(&van, &[ours.to_vec()], &HashMap::new(), true)
}

fn passes(van: &[Msg], ours: &[Msg]) -> usize {
    let j = judged(van, ours);
    assert!(j.first.is_none(), "{:?}", j.first.map(|f| f.what));
    assert_eq!(j.excused, 0, "the join rule stays apart");
    j.threaded_sends()
}

fn parts(van: &[Msg], ours: &[Msg], what: &str) {
    let Some(f) = judged(van, ours).first else { panic!("must part: {what}") };
    assert!(f.what.contains(what), "{}", f.what);
    assert_eq!(f.frame, 5);
}

#[test]
fn threaded_sends_interleave_with_the_main_threads() {
    let van = [enter(), o(1), u(10), u(11), o(2), u(12), other("rpc")];
    assert_eq!(passes(&van, &[enter(), u(10), u(11), u(12), o(1), o(2), other("rpc")]), 5);
    assert_eq!(passes(&van, &van), 0);
    let j = diverge(&[van.to_vec()], &[vec![enter(), u(10), u(11), u(12), o(1), o(2), other("rpc")]], &HashMap::new(), false);
    assert!(j.first.is_some_and(|f| f.what.contains("out of order in frame 5")), "without the rule");
}

#[test]
fn a_missing_extra_changed_or_moved_send_parts() {
    let van = [u(10), o(1), u(11), other("rpc")];
    parts(&van, &[o(1), u(11), other("rpc")], "missing in ours");
    parts(&van, &[o(1), u(12), u(10), u(11), other("rpc")], "extra in ours");
    let mut changed = u(10);
    changed.h = "changed000000000".into();
    parts(&van, &[o(1), changed, u(11), other("rpc")], "missing in ours");
    let mut moved = u(10);
    moved.f = 6;
    parts(&van, &[o(1), u(11), other("rpc"), moved], "missing in ours");
}

#[test]
fn one_entitys_sends_and_the_main_threads_keep_their_order() {
    let mut again = u(10);
    again.h = "again00000000000".into();
    parts(&[u(10), o(1), again.clone()], &[again, o(1), u(10)], "stream entity 10: out of order");
    parts(&[u(10), o(1), o(2), u(11)], &[u(10), o(2), o(1), u(11)], "stream main: out of order");
}

#[test]
fn a_parent_chain_keeps_its_order_across_batches() {
    let mut van = vec![u(10), child(11, 10)];
    van.extend((100..200).map(u));
    let mut ours = van.clone();
    ours.swap(0, 1);
    parts(&van, &ours, "stream entity 10: out of order");
}

#[test]
fn one_batch_keeps_its_order_and_two_may_interleave() {
    parts(&[u(10), u(11), o(1), u(12)], &[u(11), u(10), o(1), u(12)], "2 threaded sends in reversed order, 1 batches");
    let batch = |from: u64| (from..from + 65).map(u);
    let van: Vec<Msg> = batch(100).chain(batch(300)).collect();
    let ours: Vec<Msg> = batch(300).chain(batch(100)).collect();
    assert_eq!(passes(&van, &ours), 130);
    let mut three = ours;
    three[..65].reverse();
    parts(&van, &three, "2 batches");
}

#[test]
fn nothing_crosses_the_flushs_border() {
    parts(&[other("a"), u(10), u(11)], &[u(10), other("a"), u(11)], "out of order in frame 5");
    parts(&[u(10), u(11), other("a")], &[u(10), other("a"), u(11)], "");
    // no evidence that an ordered snapshot beside the threaded ones is the flush's
    parts(&[o(1), u(10), u(11)], &[u(10), o(1), u(11)], "out of order in frame 5");
    parts(&[u(10), u(11), o(1)], &[u(10), o(1), u(11)], "");
    assert_eq!(passes(&[enter(), o(1), u(10), u(11)], &[enter(), u(10), o(1), u(11)]), 2, "queued by the group enter");
}

#[test]
fn queued_needs_the_group_entered_that_frame_an_older_entity_and_one_send() {
    let queued = |mut v: Vec<Msg>, spawned: &[(i64, u64)]| {
        mark_queued(&mut v, &spawned.iter().copied().collect());
        v.iter().filter(|m| snap(m).is_some_and(|s| s.queued)).count()
    };
    assert_eq!(queued(vec![enter(), o(1), u(2)], &[]), 1);
    assert_eq!(queued(vec![o(1), enter()], &[]), 0, "entered after");
    assert_eq!(queued(vec![enter(), o(1)], &[(5, 1)]), 0, "spawned that frame");
    assert_eq!(queued(vec![enter(), o(1), o(1)], &[]), 0, "sent twice");
    assert_eq!(queued(vec![enter(), snapshot(6, 1, Snap { group: 7, ..Snap::default() })], &[]), 0, "a later frame");
}

#[test]
fn a_run_occlusion_may_have_sent_is_judged_exactly() {
    let player = snapshot(5, 20, Snap { group: 7, unordered: true, human: true, ..Snap::default() });
    parts(&[u(10), player.clone(), o(1), u(11)], &[u(10), o(1), player, u(11)], "out of order in frame 5");
}
