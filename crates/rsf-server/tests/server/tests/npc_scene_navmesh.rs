//! The oil rigs' and underwater labs' navmeshes worked out from a map's records (`navbuild::indscene`) against vanilla's
//! dump of the same map.

use std::path::Path;

use super::player_water::{OUT, boot_with};
use crate::npc::navbuild::indnav::{File, IndNav, load};
use crate::npc::navbuild::{bake::default_payload, indscene};

/// Bounds by bits, tile counts and resolution, in any order.
fn rows<'a>(navs: impl Iterator<Item = &'a IndNav>) -> Vec<String> {
    let mut out: Vec<String> = navs
        .map(|n| {
            let b = n.grid.p.bounds;
            let bits = |v: [f32; 3]| v.map(|x| format!("{x} {:08x}", x.to_bits()));
            format!("{:?} {:?} tiles {:?} hi-res {} moves {}", bits(b.center), bits(b.extents), n.grid.p.tile_num, n.force_hi_res, n.can_move)
        })
        .collect();
    out.sort();
    out
}

fn same_as_vanilla(map: &str, world: &str) {
    let truth = Path::new(OUT).join("truth/26139947");
    let sim = boot_with(|c| {
        c.map = Path::new(OUT).join(map);
        c.physx = false;
    });
    let w = sim.world();
    let info = w.resource::<crate::world::WorldInfo>();
    let payload = default_payload(info.size as f32);
    let any = File::read(&truth.join(indscene::ANY)).unwrap();
    let (pool, monuments) = (w.resource::<crate::truth::StringPool>(), &w.resource::<crate::truth::Prefabs>().monument_zones);
    let ours = indscene::of_map(&info.prefabs, &w.resource::<crate::physics::Physics>().library, pool, monuments, &any, &payload);
    let vanilla = load(&truth.join(format!("indnav.{world}.json")), &payload).0;
    // the mine dungeons are entities, not the map's
    let scene = vanilla.iter().filter(|n| !n.name.contains("minedungeon"));
    assert_eq!(rows(ours.iter()), rows(scene));
    assert_eq!(ours.len(), 3);
}

#[test]
#[ignore = "needs out/m2-26139947-2000, out/truth/26139947 and out/physics/26139947"]
fn the_big_maps_rigs_and_lab_are_vanillas() {
    same_as_vanilla("m2-26139947-2000/proceduralmap.2000.2026.289.map", "2000.2026");
}

#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn the_small_maps_rigs_and_lab_are_vanillas() {
    same_as_vanilla("m2-26139947/proceduralmap.1000.12345.289.map", "1000.12345");
}
