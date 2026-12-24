//! A box behind a player-built wall, on the server's own world: the 26139947 truth, colliders and
//! map (`runtime::load_world`), structures through `Planner.SpawnConstruction` and
//! `ChangeGradeAndSkin`, then the same base after a restart from its save.

use std::path::PathBuf;
use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3, v3};

use super::building::{aim_socket, builder, foundation, id_of, pose};
use super::building_fixture;
use super::building_harness::{Builder, snapshot};
use super::harness::Harness;
use crate::building::defs::grade;
use crate::building::hammer::change_grade_and_skin;
use crate::building::spawn::{Builder as By, spawn_construction};
use crate::config::ServerConfig;
use crate::conn::auth::DevAuth;
use crate::entity::bounds::{center_point, eyes_position, world_bounds};
use crate::entity::guards::{VISIBLE_MASK, is_visible, is_visible_and_can_see, is_visible_from, is_visible_two_way};
use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::loot::panel::{Looting, rpc_open_loot};
use crate::physics::Physics;
use crate::sim::Sim;
use crate::world::sav::SavFile;

const FOUNDATION: u32 = 72_949_757;
const WALL: u32 = 2_194_854_973;
const DOORWAY: u32 = 803_699_375;
const DOOR_WOOD: u32 = 1_343_928_398;
const DOOR_TOP_TIER: u32 = 170_207_918;
const HIGH_WALL_WOOD: u32 = 1_745_077_396;
const HIGH_WALL_STONE: u32 = 1_585_379_529;
const BOX: u32 = 1_560_881_570;

const AT: PVec3 = PVec3 { x: 0.0, y: 150.0, z: 0.0 };

fn live(save: Option<SavFile>) -> Builder {
    let root = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut cfg = ServerConfig::new(root.join("out/m2-26139947/proceduralmap.1000.12345.289.map"));
    cfg.truth = root.join(crate::config::DEFAULT_TRUTH);
    cfg.cfg_dir = None;
    cfg.colliders = Some(root.join(crate::config::DEFAULT_COLLIDERS));
    cfg.building = Some(root.join(crate::config::DEFAULT_BUILDING));
    cfg.combat = Some(root.join(crate::config::DEFAULT_COMBAT));
    cfg.climate = root.join(crate::config::DEFAULT_CLIMATE);
    let (map, mut content, combat) = crate::runtime::load_world(&cfg).unwrap();
    content.spawns = None;
    content.save = save;
    let mut sim = Sim::new(cfg, map, Box::new(DevAuth::default()), content);
    sim.world_mut().insert_resource(combat);
    sim.step(Duration::ZERO, Vec::new());
    Builder::new(Harness { sim, now: Duration::from_millis(1) })
}

fn place(b: &mut Builder, prefab: u32, pos: PVec3) -> Entity {
    let player = b.player();
    let w = b.h.sim.world_mut();
    let c = w.resource::<crate::building::BuildingDefs>().get(prefab).unwrap().clone();
    let by = By { planner: player, player, userid: 7, item_uid: 0, item_skin: 0, condition: None, instance_data: None };
    spawn_construction(w, &c, pos, Quat::IDENTITY, &by, None).unwrap()
}

/// The horizontal way through `e`'s thin side, and its half thickness.
fn through(w: &World, e: Entity) -> (PVec3, f32) {
    let o = world_bounds(w, e).unwrap();
    if o.extents.x < o.extents.z { (v3(1.0, 0.0, 0.0), o.extents.x) } else { (v3(0.0, 0.0, 1.0), o.extents.z) }
}

/// The RPC guards' and the other sight checks, and the loot RPC itself, for a player with its feet at `feet`
/// who looks at the box.
pub(super) fn seen(b: &mut Builder, target: Entity, feet: PVec3) -> [bool; 5] {
    let me = b.player();
    let w = b.h.sim.world_mut();
    crate::entity::antihack::teleport(w, me, feet.into());
    w.entity_mut(me).remove::<Looting>();
    let eyes = eyes_position(w, me);
    let d = rsf_physics::math::unity::normalized_managed(center_point(w, target) - eyes);
    let angles = crate::math::Vec3::new(-d.y.asin().to_degrees(), d.x.atan2(d.z).to_degrees(), 0.0);
    w.get_mut::<Player>(me).unwrap().view_angles = angles;
    let checks = [
        is_visible(w, target, me, 3.0),
        is_visible_two_way(w, target, me, 3.0),
        is_visible_from(w, target, eyes, 3.0),
        is_visible_and_can_see(w, target, eyes),
    ];
    rpc_open_loot(w, me, target);
    let looting = w.get::<Looting>(me).is_some_and(|l| l.source == Some(target));
    [checks[0], checks[1], checks[2], checks[3], looting]
}

/// What the ray from the eyes to the box meets first.
fn first_hit(b: &Builder, target: Entity) -> String {
    let w = b.h.sim.world();
    let eyes = eyes_position(w, b.player());
    let n = rsf_physics::math::unity::normalized_managed(center_point(w, target) - eyes);
    match w.resource::<Physics>().game().trace(eyes, n, 0.0, 3.0, VISIBLE_MASK, None) {
        Some(h) => format!("layer {:?} at {:.3}", h.layer, h.distance),
        None => "nothing".into(),
    }
}

const GAP: f32 = 0.6;

/// A structure and the box standing `GAP` behind it.
struct Site {
    name: String,
    structure: u64,
    target: u64,
    solid: bool,
}

fn build(b: &mut Builder, name: &str, prefab: u32, grade: Option<i32>, n: usize) -> Site {
    let at = AT + v3(20.0 * n as f32, 0.0, 0.0);
    if [WALL, DOORWAY].contains(&prefab) {
        place(b, FOUNDATION, at - v3(1.5, 0.0, 0.0));
    }
    let s = place(b, prefab, at);
    if let Some(g) = grade {
        change_grade_and_skin(b.h.sim.world_mut(), s, g, 0);
    }
    let (dir, half) = through(b.h.sim.world(), s);
    let c = world_bounds(b.h.sim.world(), s).unwrap().position;
    let target = place(b, BOX, v3(c.x, at.y, c.z) + dir * (half + GAP));
    let id = |e| b.h.sim.world().get::<Networkable>(e).unwrap().id.0;
    Site { name: name.into(), structure: id(s), target: id(target), solid: prefab != DOORWAY }
}

/// What differs from: nothing seen or looted from the front, all of it from the box's own side and
/// through the empty doorway.
fn check(b: &mut Builder, when: &str, site: &Site) -> Vec<String> {
    let find = |id| b.h.sim.world().resource::<NetIndex>().0.get(&NetId(id)).copied();
    let (Some(s), Some(target)) = (find(site.structure), find(site.target)) else {
        return vec![format!("{when} {}: gone", site.name)];
    };
    let (dir, half) = through(b.h.sim.world(), s);
    let o = world_bounds(b.h.sim.world(), s).unwrap();
    let mid = v3(o.position.x, AT.y, o.position.z);
    let mut wrong = Vec::new();
    for (side, back) in [(-1.0, 0.4), (-1.0, 0.8), (-1.0, 1.2), (1.0, GAP + 1.2)] {
        let got = seen(b, target, mid + dir * (side * (half + back)));
        let line = format!("{when} {} eyes {:+.1}: {got:?} first hit {}", site.name, side * back, first_hit(b, target));
        println!("{line}");
        if got != [side > 0.0 || !site.solid; 5] {
            wrong.push(line);
        }
    }
    wrong
}

#[test]
#[ignore = "needs out/truth, out/physics and out/m2-26139947"]
fn a_box_behind_a_built_wall_is_not_seen_nor_looted() {
    let mut b = live(None);
    let grades = [("twig", None), ("wood", Some(grade::WOOD)), ("stone", Some(grade::STONE)), ("metal", Some(grade::METAL)), ("top tier", Some(grade::TOP_TIER))];
    let walls = grades.map(|(name, g)| (format!("wall {name}"), WALL, g));
    let others = [("door wood", DOOR_WOOD), ("door top tier", DOOR_TOP_TIER), ("high wall wood", HIGH_WALL_WOOD), ("high wall stone", HIGH_WALL_STONE)];
    let others = others.map(|(name, prefab)| (name.to_string(), prefab, None));
    let doorway = ("empty doorway".to_string(), DOORWAY, Some(grade::STONE));
    let all = walls.into_iter().chain(others).chain([doorway]);
    let sites: Vec<Site> = all.enumerate().map(|(n, (name, prefab, g))| build(&mut b, &name, prefab, g, n)).collect();
    let mut wrong: Vec<String> = sites.iter().flat_map(|s| check(&mut b, "built", s)).collect();
    let (bytes, _) = crate::persist::write::to_bytes(b.h.sim.world());
    let mut again = live(Some(crate::world::sav::from_bytes(&bytes).unwrap()));
    wrong.extend(sites.iter().flat_map(|s| check(&mut again, "restarted", s)));
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// On the building fixture, so without `out/`.
#[test]
fn a_moved_wall_keeps_its_skins_colliders() {
    let mut b = builder(0.0, 0.0, &[]);
    b.give_main("wood", 100);
    let f = foundation(&mut b);
    let (fp, fq) = pose(&f);
    let held = b.hold("building.planner");
    let m = aim_socket(&b, building_fixture::WALL, id_of(&f), "foundation/sockets/wall-female/1", fp, fq, v3(0.0, 0.0, -1.5));
    let wall = snapshot(&b.place(held, &m), building_fixture::WALL).expect("wall");
    let w = b.h.sim.world_mut();
    let e = w.resource::<NetIndex>().0[&NetId(id_of(&wall))];
    let to = pose(&wall).0 + v3(0.0, 20.0, 0.0);
    let hit = |w: &World| {
        let from = to + v3(0.0, 1.5, -3.0);
        w.resource::<Physics>().game().trace(from, v3(0.0, 0.0, 1.0), 0.0, 6.0, VISIBLE_MASK, None).map(|h| h.owner)
    };
    assert_eq!(hit(w), None);
    w.get_mut::<Transform>(e).unwrap().position = to.into();
    crate::entity::colliders::move_colliders(w, e);
    assert_eq!(hit(w), Some(crate::entity::colliders::owner(NetId(id_of(&wall)))));
}
