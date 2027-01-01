//! A hiding scientist's spots (`State_MoveToCoverHiddenFromTarget.OnStateEnter`) against a vanilla fight
//! (data/vectors/server/sci2-hide): `UnityEngine.Random`'s state and the agent's position give the
//! sampled spots and their order; vanilla's sight lines, asked in order, show both by bits.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::HashMap;

use rsf_ai::animal::eqs::{EqsEnv, sample_navigable};
use rsf_ai::math::{self, V3};
use rsf_ai::rng::UnityRandom;
use rsf_ai::scientist::hide::{HIDDEN_HEIGHT, Hide};
use rsf_ai::sense::allies::can_be_seen_at_from;
use rsf_ai::senses::Facts;
use rsf_ai::vision::{Body, SightWorld};
use rsf_nav::NavMesh;
use serde_json::Value;

const LIB: &str = "/srv/agents/work/rust-builds/26139947/RustDedicated_Data/Plugins/libRustNative.so";
const NAV: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out/det/world/proceduralmap.2000.2026.289.sav.navmesh");
const ENTRIES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/vectors/server/sci2-hide/entries.json");

struct Ground<'a> {
    nav: &'a NavMesh,
    rng: UnityRandom,
}

impl EqsEnv for Ground<'_> {
    fn draw_range(&mut self, _: &'static str, min: f32, max: f32) -> f32 {
        self.rng.range(min, max)
    }
    fn donut_points(&mut self, center: V3, max: f32, min: f32, angle: f32, count: i32) -> Option<Vec<V3>> {
        let pts = self.nav.donut_points(&mut 0, center, max, min, angle, usize::try_from(count).unwrap(), true);
        (!pts.is_empty()).then_some(pts)
    }
    fn shuffled(&mut self, _: Vec<V3>) -> Option<Vec<V3>> {
        panic!("vanilla's points came from the navmesh")
    }
}

/// Vanilla's answers in the order it asked; `wrong`: the first line that is not vanilla's.
struct Asked {
    lines: std::vec::IntoIter<([u32; 3], bool)>,
    wrong: Option<String>,
}

impl SightWorld for Asked {
    fn facts(&self, _: u64) -> Option<Facts> {
        None
    }
    fn body(&self, _: u64) -> Option<Body> {
        None
    }
    fn line_occluded(&mut self, _: V3, b: V3) -> bool {
        let Some((want, occluded)) = self.lines.next() else {
            self.wrong.get_or_insert(format!("asks {b:?} after vanilla's last line"));
            return false;
        };
        if want != b.map(f32::to_bits) {
            self.wrong.get_or_insert(format!("asks {b:?}, vanilla {:?}", want.map(f32::from_bits)));
        }
        occluded
    }
    fn smoke_between(&self, _: V3, _: V3) -> bool {
        false
    }
}

fn bits<const N: usize>(v: &Value) -> [u32; N] {
    std::array::from_fn(|i| u32::try_from(v[i].as_u64().unwrap()).unwrap())
}

#[test]
#[ignore = "needs out/det/world and libRustNative.so"]
fn a_hiding_guard_weighs_vanillas_spots_in_vanillas_order() {
    let nav = NavMesh::load(LIB.as_ref(), NAV.as_ref(), 1).unwrap();
    let entries: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(ENTRIES).unwrap()).unwrap();
    let mut hides: HashMap<u64, Hide> = HashMap::new();
    let mut wrong = Vec::new();
    for e in &entries {
        let [next, lkp] = ["next", "lkp"].map(|k| bits::<3>(&e[k]).map(f32::from_bits));
        let hide = hides.entry(e["ent"].as_u64().unwrap()).or_default();
        let mut ground = Ground { nav: &nav, rng: UnityRandom { s: bits(&e["s0"]) } };
        let (points, _) = sample_navigable(&mut ground, next, hide.search_radius, hide.search_radius * 0.5, 16);
        let lines: Vec<_> = e["lines"].as_array().unwrap().iter().map(|l| (bits(&l["b"]), l["occluded"].as_bool().unwrap())).collect();
        let mut asked = Asked { lines: lines.into_iter(), wrong: None };
        for (p, _) in hide.ranked(points, lkp, next, |p| nav.distance_to_wall(&mut 0, p, 10.0, true)) {
            if !can_be_seen_at_from(&mut asked, math::add(p, HIDDEN_HEIGHT), lkp) {
                hide.last_spot = Some(p);
                break;
            }
        }
        let left = asked.lines.len();
        if let Some(why) = asked.wrong.or_else(|| (left > 0).then(|| format!("{left} of vanilla's lines not asked"))) {
            wrong.push(format!("{} f{}: {why}", e["ent"], e["frame"]));
        }
    }
    assert!(wrong.is_empty(), "{} of {} entries differ:\n{}", wrong.len(), entries.len(), wrong.join("\n"));
}
