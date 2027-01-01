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
/// The height vanilla's crocodiles keep in the lake (fishing-catch-v1's 26352, siege-wire-s4-t1's 29010).
const LEVEL: u32 = 0x40cc2d05;
/// `swimSpeed` of the prefab; theirs was 2.499 from sent positions.
const SWIM_SPEED: f32 = 2.5;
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
    let (mut level, mut fastest) = (0, 0f32);
    let mut last = at(h.sim.world(), e);
    for _ in 0..3000 {
        h.advance(FRAME);
        let w = h.sim.world();
        let p = at(w, e);
        if flags::has(w, e, RESERVED1) && [p.1, last.1].map(f32::to_bits) == [LEVEL; 2] {
            level += 1;
            fastest = fastest.max((p.0 - last.0).hypot(p.2 - last.2) / FRAME.as_secs_f32());
        }
        last = p;
    }
    assert!(level > 300, "{level} frames at vanilla's height, last {last:?}");
    assert!((fastest - SWIM_SPEED).abs() < 0.01, "it swims {fastest} m/s");
}
