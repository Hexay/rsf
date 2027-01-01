//! A live crocodile on bigmap's saved navmesh walks on land and swims in the lake
//! (`RustNavMeshAgent` with `canSwim`). Without the install or the map each test passes with a note.

use bevy_ecs::prelude::{Entity, World};

use super::harness::Harness;
use super::livestock_live::{FRAME, spawn, world_with};
use crate::base::flags::{self, RESERVED1};
use crate::entity::Transform;
use crate::world::WorldInfo;
use crate::world::layers::TerrainLayers;

const CROCODILE: &str = "assets/rust.ai/agents/crocodile/crocodile.prefab";
/// `desiredSwimDepth` of the prefab.
const DEPTH: f32 = 0.7;
const LAND: (f32, f32) = (480.0, -210.0);
const LAKE: (f32, f32) = (-104.0, -566.0);

fn live() -> Option<Harness> {
    world_with(|c| c.ai.croc_live = true)
}

fn at(w: &World, e: Entity) -> (f32, f32, f32) {
    let p = w.get::<Transform>(e).unwrap().position;
    (p.x, p.y, p.z)
}

/// The water's depth over the ground at a spot, and its surface.
fn water(w: &World, x: f32, z: f32) -> (f32, f32) {
    let level = w.resource::<TerrainLayers>().water_level(x, z);
    (level - w.resource::<WorldInfo>().height.height(x, z), level)
}

/// A spot around the lake's shore with `lo..hi` m of water.
fn spot(w: &World, lo: f32, hi: f32) -> (f32, f32) {
    let grid = || (-20..=20).flat_map(|i| (-20..=20).map(move |k| (LAKE.0 + 3.0 * i as f32, LAKE.1 + 3.0 * k as f32)));
    grid().find(|&(x, z)| (lo..hi).contains(&water(w, x, z).0)).expect("water that deep")
}

#[test]
fn a_crocodile_walks_on_land() {
    let Some(mut h) = live() else { return };
    let e = spawn(h.sim.world_mut(), CROCODILE, LAND);
    let from = at(h.sim.world(), e);
    let mut far = 0f32;
    for _ in 0..3000 {
        h.advance(FRAME);
        let p = at(h.sim.world(), e);
        far = far.max((p.0 - from.0).hypot(p.2 - from.2));
    }
    assert!(far > 2.0, "it got {far} m");
    assert!(!flags::has(h.sim.world(), e, RESERVED1), "it swims on land");
}

#[test]
fn a_crocodile_swims_below_the_surface() {
    let Some(mut h) = live() else { return };
    let (x, z) = spot(h.sim.world(), 2.0, 4.0);
    let e = spawn(h.sim.world_mut(), CROCODILE, (x, z));
    let (mut far, mut swam) = (0f32, 0);
    for _ in 0..3000 {
        h.advance(FRAME);
        let w = h.sim.world();
        let p = at(w, e);
        far = far.max((p.0 - x).hypot(p.2 - z));
        let (depth, level) = water(w, p.0, p.2);
        if flags::has(w, e, RESERVED1) && depth > 1.5 && (p.1 - (level - DEPTH)).abs() < 0.05 {
            swam += 1;
        }
    }
    assert!(far > 2.0, "it got {far} m");
    assert!(swam > 300, "{swam} frames at its swimming depth");
}
