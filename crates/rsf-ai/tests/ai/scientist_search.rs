//! Where a searching scientist goes next (`State_Search`) against a vanilla fight
//! (data/vectors/server/sci2-hide/search.json): `UnityEngine.Random`'s state before the choice gives the sampled
//! spots and the draws; the state after it and the spot chosen must be vanilla's by bits.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use rsf_ai::agent::{Agent, Params};
use rsf_ai::animal::eqs::{EqsEnv, sort_by_score_desc};
use rsf_ai::math::{self, V3};
use rsf_ai::rng::UnityRandom;
use rsf_ai::scientist::search::{Search, apart, too_near};
use rsf_nav::NavMesh;
use serde_json::Value;

use super::scientist_hide::{LIB, NAV, bits, read};

/// A guard on the navmesh: sampling starts at the polygon it stands on.
struct Guard<'a> {
    nav: &'a NavMesh,
    agent: Agent,
    rng: UnityRandom,
}

impl EqsEnv for Guard<'_> {
    fn draw_range(&mut self, _: &'static str, min: f32, max: f32) -> f32 {
        self.rng.range(min, max)
    }
    fn donut_points(&mut self, center: V3, max: f32, min: f32, angle: f32, count: i32) -> Option<Vec<V3>> {
        self.agent.donut(self.nav, center, max, min, angle, count)
    }
    fn shuffled(&mut self, _: Vec<V3>) -> Option<Vec<V3>> {
        panic!("vanilla's points came from the navmesh")
    }
}

fn floats<const N: usize>(v: &Value) -> [f32; N] {
    bits::<N>(v).map(f32::from_bits)
}

/// Where each other scientist within three radii is, or heads.
fn others(e: &Value) -> Vec<V3> {
    let at: V3 = floats(&e["at"]);
    let near = |o: &&Value| math::distance(floats(&o["at"]), at) <= 30.0;
    let place = |o: &Value| floats(if o["end"].is_array() { &o["end"] } else { &o["at"] });
    e["others"].as_array().unwrap().iter().filter(near).map(place).collect()
}

/// The spot of entry `e` and the generator's state after it. The navmesh under the last known place (`origin`) stands in
/// for that place.
fn chosen(nav: &NavMesh, e: &Value) -> (Option<V3>, [u32; 4]) {
    let iterations = u32::try_from(e["iteration"].as_u64().unwrap()).unwrap();
    let search = Search { origin: floats(&e["origin"]), iterations, ..Search::default() };
    let (next, rotation): (V3, [f32; 4]) = (floats(&e["next"]), floats(&e["rotation"]));
    let params = Params { agent_type_radius: 0.5, can_open_doors: true, update_position: true, ..Default::default() };
    let mut guard = Guard { nav, agent: Agent::new(nav, params, next, rotation), rng: UnityRandom { s: bits(&e["s0"]) } };
    let (points, connected) = search.points(&mut guard, next);
    assert!(connected);
    let (others, forward) = (others(e), math::rotate(rotation, [0.0, 0.0, 1.0]));
    let predict = e["predict"].as_bool().unwrap();
    let mut score = |p: V3| if predict { search.ahead(p, search.origin, forward) } else { apart(p, &others, guard.rng.value()) };
    let mut scored: Vec<(V3, f32)> = points.into_iter().map(|p| (p, score(p))).collect();
    sort_by_score_desc(&mut scored);
    (scored.into_iter().map(|s| s.0).find(|&p| !too_near(p, next)), guard.rng.s)
}

#[test]
#[ignore = "needs out/det/world and libRustNative.so"]
fn a_searching_guard_goes_to_vanillas_spot() {
    let nav = NavMesh::load(LIB.as_ref(), NAV.as_ref(), 1).unwrap();
    let entries = read("search.json");
    assert_eq!(entries.len(), 25);
    let mut wrong = Vec::new();
    for e in &entries {
        let name = format!("{} f{} n {}", e["ent"], e["frame"], e["iteration"]);
        let (spot, state) = chosen(&nav, e);
        if state != bits(&e["s1"]) {
            wrong.push(format!("{name}: other draws"));
        }
        if spot.map(|p| p.map(f32::to_bits)) != Some(bits(&e["destination"])) {
            wrong.push(format!("{name}: {spot:?}, vanilla {:?}", floats::<3>(&e["destination"])));
        }
    }
    assert!(wrong.is_empty(), "{} differences over {} entries:\n{}", wrong.len(), entries.len(), wrong.join("\n"));
}
