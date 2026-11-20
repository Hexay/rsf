//! Building blocks through `DoPlace` on the fixture (tests::building_fixture): a foundation on
//! the sloped synthetic terrain, a wall on its socket, and the rejections (through rock,
//! overlapping, unaffordable).

use std::time::Duration;

use rsf_net::Packet;
use rsf_physics::{Quat, QueryFilter, Vec3, v3 as pv3};
use rsf_proto::generated::protobuf::CreateBuilding;

use super::building_fixture::*;
use super::building_harness::*;
use super::harness::Harness;
use crate::building::geom::{euler, rot};
use crate::entity::NetIndex;

/// The synthetic map's height at x (it rises 0.05 m per m eastward, 5 m at the origin).
pub fn h(x: f32) -> f32 {
    5.0 + 0.05 * x
}

/// A builder standing at `(x, h(x), z)`, with `rocks` (World boxes) in the world.
pub fn builder(x: f32, z: f32, rocks: &[([f32; 3], [f32; 3])]) -> Builder {
    let spawn = [x, h(x), z];
    Builder::new(Harness::with_content(
        |c| c.spawn_point = Some((spawn, Some(0.0))),
        content(rocks),
    ))
}

pub fn eyes(b: &Builder) -> Vec3 {
    let w = b.h.sim.world();
    let p: Vec3 = w
        .get::<crate::entity::Transform>(b.player())
        .unwrap()
        .position
        .into();
    p + pv3(0.0, 1.5, 0.0)
}

fn pv(v: Vec3) -> rsf_proto::generated::unityengine::Vector3 {
    v3(v.x, v.y, v.z)
}

/// Aimed from the eyes at a terrain point; `yaw` turns the result (`CreateBuilding.rotation`).
pub fn aim(b: &Builder, block: u32, at: Vec3, normal: Vec3, yaw: f32) -> CreateBuilding {
    let o = eyes(b);
    let d = (at - o).normalize_or_zero();
    let mut m = on_terrain(block, pv(at), pv(normal), pv(o), pv(d));
    m.rotation = v3(0.0, yaw, 0.0);
    m
}

/// Aimed at `socket` of the placed entity `target` (pose `pos`, `q`), in its local space.
pub fn aim_socket(
    b: &Builder,
    block: u32,
    target: u64,
    socket: &str,
    pos: Vec3,
    q: Quat,
    local: Vec3,
) -> CreateBuilding {
    let inv = q.conjugate();
    let world_at = pos + q.rotate(local);
    let o = eyes(b);
    let lo = inv.rotate(o - pos);
    let ld = inv.rotate((world_at - o).normalize_or_zero());
    on_socket(block, target, pooled(socket), pv(local), pv(lo), pv(ld))
}

/// The pose of a snapshot: position and `Quaternion.Euler(rot)`.
pub fn pose(e: &rsf_proto::generated::protobuf::Entity) -> (Vec3, Quat) {
    let be = e.base_entity.as_deref().unwrap();
    (
        pv3(be.pos.x, be.pos.y, be.pos.z),
        euler(pv3(be.rot.x, be.rot.y, be.rot.z)),
    )
}

pub fn id_of(e: &rsf_proto::generated::protobuf::Entity) -> u64 {
    e.base_networkable.as_deref().unwrap().uid.0
}

fn toasted(ps: &[Packet], token: &str) -> bool {
    commands(ps).iter().any(|c| c.contains(token))
}

/// A foundation 4 m east of a player at the origin.
pub fn foundation(b: &mut Builder) -> rsf_proto::generated::protobuf::Entity {
    let held = b.hold("building.planner");
    let m = aim(
        b,
        FOUNDATION,
        pv3(4.0, h(4.0), 0.0),
        pv3(0.0, 1.0, 0.0),
        0.0,
    );
    let ps = b.place(held, &m);
    snapshot(&ps, FOUNDATION).unwrap_or_else(|| panic!("no foundation: {:?}", commands(&ps)))
}

#[test]
fn a_foundation_lands_on_the_terrain_facing_the_aim() {
    let mut b = builder(0.0, 0.0, &[]);
    b.give_main("wood", 100);
    let held = b.hold("building.planner");
    let m = aim(
        &b,
        FOUNDATION,
        pv3(4.0, h(4.0), 0.0),
        pv3(0.0, 1.0, 0.0),
        0.0,
    );
    let ps = b.place(held, &m);
    let f = snapshot(&ps, FOUNDATION).unwrap_or_else(|| panic!("{:?}", commands(&ps)));
    let be = f.base_entity.as_deref().unwrap();
    assert_eq!((be.pos.x, be.pos.y, be.pos.z), (4.0, h(4.0), 0.0));
    assert!(
        (be.rot.y - 90.0).abs() < 1e-3 && be.rot.x.abs() < 1e-3,
        "{:?}",
        be.rot
    );
    assert_eq!(be.flags, crate::building::block::flags::DEMOLISH);
    assert_eq!(f.base_combat.as_deref().unwrap().health, 10.0);
    assert_eq!(f.building_block.as_deref().unwrap().grade, 0);
    assert_eq!(f.decay_entity.as_deref().unwrap().building_id, 1);
    assert!(commands(&ps).contains(&format!("note.inv \"{WOOD}\" \"-50\"")));
    assert_eq!(b.amount(WOOD), 50);
    let fx = pooled("assets/bundled/prefabs/fx/build/frame_place.prefab");
    assert!(ps.iter().any(
        |p| matches!(p, Packet::Effect(e) if e.0.pooledstringid == fx && e.0.entity.0 == id_of(&f))
    ));
    // Its twig skin collides: later raycasts and AntiHack see the block.
    let w = b.h.sim.world();
    let phys = w.resource::<crate::physics::Physics>();
    let hit = phys
        .world
        .raycast(
            pv3(4.0, 20.0, 0.0),
            pv3(0.0, -1.0, 0.0),
            30.0,
            &QueryFilter::mask(1 << 21),
        )
        .unwrap();
    assert!((hit.point.y - h(4.0)).abs() < 1e-3, "{hit:?}");
    b.h.advance(Duration::from_millis(100));
    let e = b.h.sim.world().resource::<NetIndex>().0[&crate::entity::NetId(id_of(&f))];
    assert_eq!(
        b.h.sim
            .world()
            .get::<crate::stability::Stability>(e)
            .unwrap()
            .cached_stability,
        1.0
    );
}

#[test]
fn a_wall_takes_the_foundation_socket_and_its_building() {
    let mut b = builder(0.0, 0.0, &[]);
    b.give_main("wood", 100);
    let f = foundation(&mut b);
    let (fp, fq) = pose(&f);
    let held = b.hold("building.planner");
    let socket = "foundation/sockets/wall-female/1";
    let m = aim_socket(&b, WALL, id_of(&f), socket, fp, fq, pv3(0.0, 0.0, -1.5));
    let ps = b.place(held, &m);
    let w = snapshot(&ps, WALL).unwrap_or_else(|| panic!("no wall: {:?}", commands(&ps)));
    let (wp, wq) = pose(&w);
    let at = fp + rot(fq, pv3(0.0, 0.0, -1.5));
    assert!((wp - at).length() < 1e-4, "{wp:?} vs {at:?}");
    // The wall stands up along the foundation edge (its local up is world up).
    assert!((wq.rotate(pv3(0.0, 1.0, 0.0)) - pv3(0.0, 1.0, 0.0)).length() < 1e-4);
    assert_eq!(w.decay_entity.as_deref().unwrap().building_id, 1);
    assert_eq!(b.amount(WOOD), 0);
    b.h.advance(Duration::from_millis(100));
    let world = b.h.sim.world();
    let we = world.resource::<NetIndex>().0[&crate::entity::NetId(id_of(&w))];
    let links = world.get::<crate::stability::Links>(we).unwrap();
    let fe = world.resource::<NetIndex>().0[&crate::entity::NetId(id_of(&f))];
    assert!(
        links
            .links
            .iter()
            .any(|l| l.connections.iter().any(|c| c.0 == fe))
    );
    let s = world
        .get::<crate::stability::Stability>(we)
        .unwrap()
        .cached_stability;
    assert!((s - 0.7).abs() < 1e-6, "{s}");
    // The same socket again: occupied.
    b.give_main("wood", 50);
    let held = b.hold("building.planner");
    let m = aim_socket(&b, WALL, id_of(&f), socket, fp, fq, pv3(0.0, 0.0, -1.5));
    let ps = b.place(held, &m);
    assert!(
        snapshot(&ps, WALL).is_none() && toasted(&ps, "error_sockectoccupied"),
        "{:?}",
        commands(&ps)
    );
}

#[test]
fn placing_through_rock_is_refused() {
    let mut b = builder(0.0, 0.0, &[([2.0, 6.0, 0.0], [0.5, 4.0, 4.0])]);
    b.give_main("wood", 50);
    let held = b.hold("building.planner");
    let m = aim(
        &b,
        FOUNDATION,
        pv3(4.0, h(4.0), 0.0),
        pv3(0.0, 1.0, 0.0),
        0.0,
    );
    let ps = b.place(held, &m);
    assert!(snapshot(&ps, FOUNDATION).is_none());
    assert!(toasted(&ps, "error_throughrock"), "{:?}", commands(&ps));
    assert_eq!(b.amount(WOOD), 50);
}

#[test]
fn an_overlapping_foundation_is_refused() {
    let mut b = builder(0.0, 0.0, &[]);
    b.give_main("wood", 100);
    foundation(&mut b);
    let held = b.hold("building.planner");
    let m = aim(
        &b,
        FOUNDATION,
        pv3(4.0, h(4.0), 0.0),
        pv3(0.0, 1.0, 0.0),
        0.0,
    );
    let ps = b.place(held, &m);
    assert!(snapshot(&ps, FOUNDATION).is_none());
    // GetBlockedByErrorFromEntity: a building block hit names its construction.
    let want = "gametip.showtoast_translated \"5\" \"\" \"Blocked by Foundation\" \"False\"";
    assert_eq!(commands(&ps), [want]);
    assert_eq!(b.amount(WOOD), 50);
}

#[test]
fn an_unaffordable_block_reports_its_cost() {
    let mut b = builder(0.0, 0.0, &[]);
    b.give_main("wood", 10);
    let held = b.hold("building.planner");
    let m = aim(
        &b,
        FOUNDATION,
        pv3(4.0, h(4.0), 0.0),
        pv3(0.0, 1.0, 0.0),
        0.0,
    );
    let ps = b.place(held, &m);
    assert!(snapshot(&ps, FOUNDATION).is_none());
    let name = pooled("client_onrepairfailedresources");
    let rpc = ps.iter().find_map(|p| match p {
        Packet::RpcMessage(r) if r.name_id == name => Some(r.args.clone()),
        _ => None,
    });
    let list = <rsf_proto::generated::protobuf::ItemAmountList as rsf_proto::Message>::decode(
        &rpc.unwrap(),
        rsf_proto::Limits::NONE,
    )
    .unwrap();
    assert_eq!((list.item_id, list.amount), (vec![WOOD], vec![50.0]));
    assert_eq!(b.amount(WOOD), 10);
}
