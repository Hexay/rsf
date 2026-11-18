//! Generic oracle rows (data/oracle, docs/truth/TRUTH-EXTRACTOR.md § Oracle) against this crate's ports.
//! The world's map is out/ (`task m2:sav`); without it the check skips.
#![allow(clippy::unwrap_used)]

use rsf_physics::Terrain;
use rsf_vectors::oracle::{Out, check};

const MAP: &str = "../../out/m2-26139947/proceduralmap.1000.12345.289.map";

#[test]
fn terrain_height() {
    let Ok(bytes) = std::fs::read(MAP) else {
        println!("oracle terrain-height: skipped, no {MAP}");
        return;
    };
    let terrain = Terrain::from_map(&rsf_map::parse(&bytes).unwrap()).unwrap();
    check("terrain-height", |_, r| Some(vec![Out::F32(terrain.height(r.f32(0), r.f32(2)))])).unwrap().assert();
}
