//! PhysX's answers for touching boxes whose overlap depends on which box comes first (the query's does), written by
//! crates/rsf-physx/tests/obb_obb.rs. A row: half extents, position, rotation of both boxes as hex f32 bits, then the
//! answer with the first box as the query and with the second.
#![allow(clippy::unwrap_used)]

use rsf_physics::{Geom, Obb, Volume, quat, v3};

fn obb(f: &[f32]) -> Obb {
    Obb { half: v3(f[0], f[1], f[2]), center: v3(f[3], f[4], f[5]), rotation: quat(f[6], f[7], f[8], f[9]) }
}

#[test]
fn touching_boxes_overlap_as_in_physx_in_both_orders() {
    let rows = include_str!("data/obb_obb.txt").lines();
    let mut n = 0;
    for row in rows {
        let words: Vec<&str> = row.split_whitespace().collect();
        let floats: Vec<f32> = words[..20].iter().map(|w| f32::from_bits(u32::from_str_radix(w, 16).unwrap())).collect();
        let (a, b) = (obb(&floats[..10]), obb(&floats[10..]));
        let answer = |query: &Obb, own: &Obb| if Geom::Box(*own).overlaps(&Volume::Box(*query)) { "1" } else { "0" };
        assert_eq!([answer(&a, &b), answer(&b, &a)], words[20..], "row {n}: {a:?} {b:?}");
        n += 1;
    }
    assert!(n >= 100, "{n} rows");
}
