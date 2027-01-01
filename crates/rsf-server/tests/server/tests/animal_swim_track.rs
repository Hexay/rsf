//! A frog's walk against vanilla's: det-critters' frog 24807 from its first roam, its `EntityPosition`s
//! bit for bit, all on land. Only the spawn spot and the random state vanilla drew its roam from are
//! given. Without the install or the unpacked entry the test passes with a note.

use std::time::Duration;

use bevy_ecs::prelude::{Entity, With};

use super::livestock_live::{spawn, world_on};
use crate::entity::Transform;
use crate::entity::player::Player;
use crate::math::Vec3;
use crate::rand::shared::Shared;
use crate::world::WorldInfo;

const FROG: &str = "assets/rust.ai/agents/frog/frog.prefab";
const MAP: &str = "out/regress/det-critters/proceduralmap.2000.2026.289.map";
const NAVMESH: &str = "out/regress/det-critters/window.navmesh";
const AT: (f32, f32) = (-244.0, 462.0);
/// `Random.state` before `State_Roam.TrySetRoamDestination` at frame 839.
const ROAM: [u32; 4] = [1949026701, 3609131734, 1614095963, 4294411683];
const FRAME: Duration = Duration::from_micros(31250);
/// The frames after the roam's start and the position sent then.
const TRACK: [(u32, [u32; 3]); 25] = [
    (1, [0xc373fecf, 0x40d2819b, 0x43e7045c]),
    (4, [0xc373fb3c, 0x40d30765, 0x43e71170]),
    (8, [0xc373f678, 0x40d3b9c7, 0x43e722e0]),
    (11, [0xc373f2e5, 0x40d43f91, 0x43e72ff4]),
    (14, [0xc373ef52, 0x40d4c55a, 0x43e73d08]),
    (17, [0xc373ebbf, 0x40d54b24, 0x43e74a1c]),
    (19, [0xc373e95d, 0x40d589ea, 0x43e752d4]),
    (23, [0xc373e499, 0x40d600d6, 0x43e76444]),
    (26, [0xc373e106, 0x40d65a07, 0x43e77158]),
    (29, [0xc373dd73, 0x40d6b338, 0x43e77e6c]),
    (31, [0xc373db11, 0x40d6eeae, 0x43e78724]),
    (34, [0xc373d77e, 0x40d747df, 0x43e79438]),
    (37, [0xc373d3eb, 0x40d7a110, 0x43e7a14c]),
    (40, [0xc373d058, 0x40d7fa41, 0x43e7ae60]),
    (44, [0xc373cb94, 0x40d8712d, 0x43e7bfd0]),
    (47, [0xc373c801, 0x40d8ca5e, 0x43e7cce4]),
    (50, [0xc373c46e, 0x40d9238f, 0x43e7d9f8]),
    (52, [0xc373c20c, 0x40d95f06, 0x43e7e2b0]),
    (55, [0xc373be79, 0x40d9b837, 0x43e7efc4]),
    (58, [0xc373bae6, 0x40da1168, 0x43e7fcd8]),
    (62, [0xc373b622, 0x40da8854, 0x43e80e48]),
    (65, [0xc373b28f, 0x40dae185, 0x43e81b5c]),
    (68, [0xc373aefc, 0x40db3ab6, 0x43e82870]),
    (71, [0xc373ab68, 0x40db93ea, 0x43e83584]),
    (74, [0xc373aa36, 0x40dbb1a8, 0x43e839e0]),
];

#[test]
fn a_frog_walks_vanillas_track() {
    let Some(mut h) = world_on(MAP, NAVMESH, |_| (), |_| ()) else { return };
    h.join(1, 7);
    let w = h.sim.world_mut();
    let player = w.query_filtered::<Entity, With<Player>>().single(w).unwrap();
    let e = spawn(w, FROG, AT);
    let start = w.get::<Transform>(e).unwrap().position;
    let (x, z) = (start.x + 30.0, start.z);
    let y = w.resource::<WorldInfo>().height.height(x, z);
    crate::entity::antihack::teleport(w, player, Vec3::new(x, y, z));
    let mut track = Vec::new();
    for _ in 0..3000 {
        let w = h.sim.world_mut();
        if track.is_empty() {
            w.insert_resource(Shared::at_state(ROAM));
        }
        h.advance(FRAME);
        let p = h.sim.world().get::<Transform>(e).unwrap().position;
        // Gotcha: waking binds it to the navmesh, which lifts it without a step
        if (p.x, p.z) != AT {
            track.push(p);
        }
        if track.len() > 80 {
            break;
        }
    }
    let w = h.sim.world();
    let seen = crate::entity::close_connections::has_close_connections(w, start, 128.0);
    assert!(track.len() > 80, "it never walked (a player near: {seen}, flags {:#x})", crate::base::flags::get(w, e));
    let bits = |p: Vec3| [p.x, p.y, p.z].map(f32::to_bits);
    let off: Vec<_> = TRACK
        .iter()
        .map(|&(k, want)| (k, want, track[k as usize - 1]))
        .filter(|&(_, want, got)| bits(got) != want)
        .map(|(k, want, got)| (k, want.map(f32::from_bits), got))
        .collect();
    assert!(off.is_empty(), "{} of {} positions differ: {:?}", off.len(), TRACK.len(), &off[..off.len().min(4)]);
    assert_eq!(bits(track[79]), TRACK[24].1, "it rests where vanilla's does");
}
