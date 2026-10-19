//! The fixture against the real truth dump (`RSF_TRUTH`, default out/truth/25675327): its sockets
//! are the dump's, and the full socket lists (corner, neighbour, wallpaper … sockets included)
//! give the same support values as tests::stability.

use std::path::PathBuf;

use super::harness::Harness;
use super::stability::{Base, madd};
use crate::sim::Content;
use crate::stability::BlockDefs;
use crate::stability::fixture::{FLOOR, FOUNDATION, WALL, block_defs, link_fields};

fn truth_dir() -> PathBuf {
    std::env::var_os("RSF_TRUTH").map_or_else(
        || {
            PathBuf::from(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../out/truth/25675327"
            ))
        },
        PathBuf::from,
    )
}

fn real_base() -> Base {
    let dir = truth_dir();
    let content = Content {
        truth: crate::truth::load(&dir).unwrap(),
        blocks: BlockDefs::load(&dir).unwrap(),
        ..Default::default()
    };
    Base {
        h: Harness::with_content(|_| {}, content),
        origin: crate::math::Vec3::new(10.0, 5.0, 10.0),
    }
}

#[test]
#[ignore = "needs out/truth (or RSF_TRUTH)"]
fn fixture_sockets_are_the_dumps() {
    let real = BlockDefs::load(&truth_dir()).unwrap();
    let fixture = block_defs();
    for id in [FOUNDATION, WALL, FLOOR] {
        let (r, f) = (real.get(id).unwrap(), fixture.get(id).unwrap());
        assert_eq!((r.stability, r.grounded), (f.stability, f.grounded), "{id}");
        for s in f.sockets.iter() {
            let rs = r.sockets.iter().find(|x| x.name == s.name).unwrap();
            assert_eq!(link_fields(rs), link_fields(s), "{}", s.name);
        }
    }
}

#[test]
#[ignore = "needs out/truth (or RSF_TRUTH)"]
fn the_full_socket_lists_give_the_fixtures_values() {
    let wall = madd(0.0, 1.0, 0.7);

    let mut b = real_base();
    let f = b.foundation();
    let mut walls = Vec::new();
    for level in 0..9 {
        walls.push(b.south(level));
        b.step();
    }
    assert_eq!(b.stability(f), Some((1.0, 1)));
    assert_eq!(b.stability(walls[0]), Some((wall, 2)));
    assert_eq!(b.stability(walls[1]), Some((madd(0.0, wall, 0.7), 3)));
    assert!(b.alive(walls[7]) && !b.alive(walls[8]));

    let mut b = real_base();
    b.foundation();
    b.south(0);
    b.north(0);
    b.step();
    let fl = b.floor();
    b.step();
    assert_eq!(
        b.stability(fl),
        Some((madd(madd(0.0, wall, 0.25), wall, 0.25), 3))
    );

    let mut b = real_base();
    b.foundation();
    let s = b.south(0);
    b.step();
    let w = b.west(0);
    b.step();
    let both = madd(wall, wall, 0.1);
    assert_eq!(
        (b.stability(s).unwrap().0, b.stability(w).unwrap().0),
        (both, both)
    );
}
