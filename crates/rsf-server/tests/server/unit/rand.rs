use std::collections::HashMap;

use bevy_ecs::prelude::World;
use rsf_server::rand::*;

fn after(seed: i32, n: usize) -> [u32; 4] {
    let mut g = UnityRandom::init_state(seed);
    for _ in 0..n {
        g.next_u32();
    }
    g.s
}

fn call(s0: [u32; 4], s1: [u32; 4]) -> [u32; 8] {
    [s0[0], s0[1], s0[2], s0[3], s1[0], s1[1], s1[2], s1[3]]
}

fn world(draws: HashMap<String, Vec<[u32; 8]>>) -> World {
    let mut w = World::new();
    w.insert_resource(SimStreams::default());
    w.insert_resource(Draws::new(draws));
    w
}

#[test]
fn a_pinned_site_replays_vanilla_then_falls_back_to_the_sim_rng() {
    let mut w = world(HashMap::from([("A.M".to_owned(), vec![call(after(7, 0), after(7, 2))])]));
    let mut vanilla = UnityRandom::init_state(7);
    assert_eq!(range(&mut w, "A.M", 0.0, 10.0), vanilla.range(0.0, 10.0));
    assert_eq!(range_int(&mut w, "A.M", 0, 100), vanilla.range_int(0, 100));
    let fresh = SimStreams::default();
    assert_eq!(value(&mut w, "A.M"), fresh.peek("A.M").value(), "the recording has no third draw");
    assert_eq!(value(&mut w, "Other.M"), fresh.peek("Other.M").value());
}

/// regress tapclock-loottags-s22: vanilla's RecoverFromWounded call drew twice, ours once; the
/// next recovery continued the first call instead of opening the second.
#[test]
fn an_ended_call_opens_the_next_one_though_it_drew_less_than_vanillas() {
    let calls = vec![call(after(3, 0), after(3, 2)), call(after(9, 0), after(9, 2))];
    let mut w = world(HashMap::from([("A.M".to_owned(), calls)]));
    assert_eq!(value(&mut w, "A.M"), UnityRandom::init_state(3).value());
    end_call(&mut w, "A.M");
    assert_eq!(value(&mut w, "A.M"), UnityRandom::init_state(9).value());
}

#[test]
fn an_unpinned_draw_at_one_site_leaves_every_other_site_alone() {
    let (mut a, mut b) = (world(HashMap::new()), world(HashMap::new()));
    value(&mut b, "New.Draw");
    range(&mut b, "New.Draw", 0.0, 1.0);
    for site in ["X.M", "Y.M"] {
        assert_eq!(range(&mut a, site, 0.0, 9.0), range(&mut b, site, 0.0, 9.0), "{site}");
    }
    assert_ne!(value(&mut a, "X.M"), value(&mut a, "Y.M"), "sites have their own seeds");
}

#[test]
fn an_outer_call_resumes_after_a_nested_one_in_the_global_stream() {
    // Vanilla: A draws, then calls B (one draw), then draws again — one stream.
    let mut w = world(HashMap::from([
        ("A.M".to_owned(), vec![call(after(3, 0), after(3, 3))]),
        ("B.M".to_owned(), vec![call(after(3, 1), after(3, 2))]),
    ]));
    let mut vanilla = UnityRandom::init_state(3);
    let want = [vanilla.value(), vanilla.value(), vanilla.value()];
    let got = [value(&mut w, "A.M"), value(&mut w, "B.M"), value(&mut w, "A.M")];
    assert_eq!(got, want);
    let draws = w.resource::<Draws>();
    let a = draws.sites["A.M"].live.unwrap();
    assert_eq!(a.0.s, a.1, "A's call ends where vanilla's did");
}

#[test]
fn an_outer_call_first_drawn_after_its_nested_one_starts_where_that_ended() {
    // Vanilla: SV_Launch opens, AimConeUtil draws twice inside it, then SV_Launch draws once.
    let mut w = world(HashMap::from([
        ("BaseLauncher.SV_Launch".to_owned(), vec![call(after(9, 0), after(9, 3))]),
        ("AimConeUtil.GetModifiedAimConeDirection".to_owned(), vec![call(after(9, 0), after(9, 2))]),
    ]));
    let mut vanilla = UnityRandom::init_state(9);
    let cone = vanilla.inside_unit_circle();
    let loss = vanilla.range(1.0, 2.0);
    assert_eq!(inside_unit_circle(&mut w, "AimConeUtil.GetModifiedAimConeDirection"), cone);
    assert_eq!(range(&mut w, "BaseLauncher.SV_Launch", 1.0, 2.0), loss);
}

#[test]
fn without_draws_it_is_the_sites_sim_rng_draw_for_draw() {
    let mut w = world(HashMap::new());
    let mut sim = SimStreams::default().peek("A.M");
    assert_eq!(range(&mut w, "A.M", -1.0, 1.0), sim.range(-1.0, 1.0));
    assert_eq!(range_int(&mut w, "A.M", 0, 6), sim.range_int(0, 6));
    assert_eq!(value(&mut w, "A.M"), sim.value());
}

#[test]
fn tagged_calls_open_only_in_their_containers_scope() {
    // Calls for containers 5 (absent here) and 9, then an untagged one.
    let calls = vec![call(after(1, 0), after(1, 1)), call(after(2, 0), after(2, 1)), call(after(3, 0), after(3, 1))];
    let mut w = World::new();
    w.insert_resource(SimStreams::default());
    w.insert_resource(Draws::tagged(HashMap::from([("L.P".to_owned(), calls)]), &HashMap::from([("L.P".to_owned(), vec![5, 9])])));
    assert_eq!(value(&mut w, "L.P"), UnityRandom::init_state(3).value(), "outside a scope: the untagged call");
    assert_eq!(with_scope(&mut w, Some(9), |w| value(w, "L.P")), UnityRandom::init_state(2).value());
    let sim = SimStreams::default().peek("L.P").value();
    assert_eq!(with_scope(&mut w, Some(7), |w| value(w, "L.P")), sim, "no call of 7's: its own stream");
}
