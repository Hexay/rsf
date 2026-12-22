use rsf_server::entity::rpc::{FINISH_LOADING, START_LOADING};

use super::*;

fn diverge(van: &[Vec<Msg>], ours: &[Vec<Msg>], names: &HashMap<u8, String>) -> Judged {
    super::diverge(van, ours, names, true)
}

fn m(f: i64, h: &str) -> Msg {
    Msg { f, ty: 149, len: 5, h: format!("{h:0<16}"), rpc: None, ent: None, seen: None }
}

/// A snapshot of entity `e`.
fn s(f: i64, h: &str, e: u64) -> Msg {
    Msg { ent: Some(e), ..m(f, h) }
}

fn rpc(f: i64, h: &str, id: u32) -> Msg {
    Msg { rpc: Some(id), ent: Some(1), ..m(f, h) }
}

/// A join on frame 5: StartLoading, `body`, FinishLoading, then a send on frame 9.
fn join(body: Vec<Msg>) -> Vec<Vec<Msg>> {
    let mut v = vec![m(3, "pre"), rpc(5, "start", START_LOADING)];
    v.extend(body);
    v.extend([rpc(7, "finish", FINISH_LOADING), m(9, "z")]);
    vec![v]
}

#[test]
fn a_same_frame_swap_is_the_first_divergence() {
    let van = vec![vec![m(3, "a"), m(5, "kill"), m(5, "rpc"), m(9, "z")]];
    let ours = vec![vec![m(3, "a"), m(5, "rpc"), m(5, "kill"), m(9, "z")]];
    let Some(f) = diverge(&van, &ours, &HashMap::new()).first else { panic!("a swap parts") };
    assert_eq!((f.stream, f.frame), ("sends", 5));
    assert!(f.what.contains("out of order in frame 5"), "{}", f.what);
}

#[test]
fn identical_streams_have_no_divergence_and_a_moved_frame_does() {
    let s = vec![vec![m(1, "a"), m(2, "b")], vec![m(4, "c")]];
    assert!(diverge(&s, &s, &HashMap::new()).first.is_none());
    let moved = vec![vec![m(1, "a"), m(2, "b")], vec![m(6, "c")]];
    let Some(f) = diverge(&s, &moved, &HashMap::new()).first else { panic!("moved") };
    assert_eq!(f.frame, 4);
    assert!(f.what.contains("at vanilla frame 4, ours 6"), "{}", f.what);
}

#[test]
fn join_span_interleaved_streams_in_order_pass_and_are_counted() {
    let van = join(vec![s(5, "a1", 10), s(5, "b1", 20), s(5, "a2", 10), s(6, "c1", 30), s(6, "b2", 20)]);
    let ours = join(vec![s(5, "b1", 20), s(5, "a1", 10), s(5, "a2", 10), s(6, "b2", 20), s(6, "c1", 30)]);
    let j = diverge(&van, &ours, &HashMap::new());
    assert!(j.first.is_none(), "{:?}", j.first.map(|f| f.what));
    assert_eq!(j.excused, 4);
}

#[test]
fn join_span_in_stream_swap_fails() {
    let van = join(vec![s(5, "a1", 10), s(5, "b1", 20), s(5, "a2", 10)]);
    let ours = join(vec![s(5, "b1", 20), s(5, "a2", 10), s(5, "a1", 10)]);
    let Some(f) = diverge(&van, &ours, &HashMap::new()).first else { panic!("in-stream swap parts") };
    assert!(f.what.contains("stream entity 10: out of order"), "{}", f.what);
    assert_eq!(f.frame, 5);
}

#[test]
fn join_span_missing_extra_and_changed_sends_fail() {
    let van = join(vec![s(5, "a1", 10), s(5, "b1", 20)]);
    let Some(f) = diverge(&van, &join(vec![s(5, "b1", 20)]), &HashMap::new()).first else { panic!("missing") };
    assert!(f.what.contains("stream entity 10: missing in ours"), "{}", f.what);
    let Some(f) = diverge(&van, &join(vec![s(5, "b1", 20), s(5, "a1", 10), s(5, "x", 30)]), &HashMap::new()).first else { panic!("extra") };
    assert!(f.what.contains("stream entity 30: extra in ours"), "{}", f.what);
    let Some(f) = diverge(&van, &join(vec![s(5, "b1", 20), s(6, "a1", 10)]), &HashMap::new()).first else { panic!("moved frame") };
    assert!(f.what.contains("stream entity 10: missing in ours"), "{}", f.what);
}

#[test]
fn outside_the_join_span_and_without_one_order_stays_exact() {
    let mut van = join(vec![s(5, "a1", 10)]);
    let mut ours = join(vec![s(5, "a1", 10)]);
    van[0].extend([s(9, "p", 40), s(9, "q", 50)]);
    ours[0].extend([s(9, "q", 50), s(9, "p", 40)]);
    let Some(f) = diverge(&van, &ours, &HashMap::new()).first else { panic!("after the span") };
    assert!(f.what.contains("out of order in frame 9"), "{}", f.what);
    let (pre_v, pre_o) = (vec![vec![s(1, "b", 20), s(1, "a", 10)]], vec![vec![s(1, "a", 10), s(1, "b", 20)]]);
    let mut v = pre_v.clone();
    v[0].extend(join(vec![])[0].clone());
    let mut o = pre_o.clone();
    o[0].extend(join(vec![])[0].clone());
    let Some(f) = diverge(&v, &o, &HashMap::new()).first else { panic!("before the span") };
    assert!(f.what.contains("out of order in frame 1"), "{}", f.what);
    let no_finish = |b: Vec<Msg>| vec![[vec![rpc(5, "start", START_LOADING)], b].concat()];
    let j = diverge(&no_finish(vec![s(5, "a", 10), s(5, "b", 20)]), &no_finish(vec![s(5, "b", 20), s(5, "a", 10)]), &HashMap::new());
    assert!(j.first.is_some_and(|f| f.what.contains("out of order in frame 5")));
    assert_eq!(j.excused, 0);
}

#[test]
fn only_the_first_join_span_of_a_connection_is_relaxed() {
    let mut van = join(vec![]);
    let mut ours = join(vec![]);
    let again = |b: Vec<Msg>| [vec![rpc(10, "start", START_LOADING)], b, vec![rpc(11, "finish", FINISH_LOADING)]].concat();
    van[0].extend(again(vec![s(10, "a", 10), s(10, "b", 20)]));
    ours[0].extend(again(vec![s(10, "b", 20), s(10, "a", 10)]));
    let Some(f) = diverge(&van, &ours, &HashMap::new()).first else { panic!("a respawn's span is exact") };
    assert!(f.what.contains("out of order in frame 10"), "{}", f.what);
}
