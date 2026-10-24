//! The tool cupboard on the building fixture: the deployer authorised, `AddAuthorize` /
//! `RemoveSelfAuthorize` / `ClearList` and the snapshot's list, building blocked inside another's
//! privilege (placement, upgrade, demolish) and allowed after authorising, no second cupboard.

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::{Packet, Payload, RpcMessage};
use rsf_physics::{Vec3, v3 as pv3};
use rsf_proto::generated::protobuf::{BuildingPrivilege, CreateBuilding};

use super::building::{aim_socket, builder, eyes, foundation, id_of, pose};
use super::building_fixture::*;
use super::building_harness::*;
use super::harness::packets;
use super::privilege_fixture::CUPBOARD;
use crate::privilege::rpc::{ADD_AUTHORIZE, CLEAR_LIST, REMOVE_SELF_AUTHORIZE};

/// The fixture player's SteamID (`Builder::new` joins as 7).
pub const ME: u64 = 7;

pub fn rpc(b: &mut Builder, id: u64, name_id: u32, args: Vec<u8>) -> Vec<Packet> {
    let m = RpcMessage {
        entity: id,
        name_id,
        args,
    };
    let mut out = b.h.send(1, m.encode().unwrap());
    out.extend(b.h.advance(Duration::from_millis(200)));
    packets(&out, 1)
}

/// `CreateBuilding` aimed at the world `offset` from the placed entity's pivot (no socket).
pub fn on_entity(
    b: &Builder,
    block: u32,
    target: &rsf_proto::generated::protobuf::Entity,
    offset: Vec3,
) -> CreateBuilding {
    let (pos, q) = pose(target);
    let inv = q.conjugate();
    let local = inv.rotate(offset);
    let o = eyes(b);
    let lo = inv.rotate(o - pos);
    let ld = inv.rotate((pos + q.rotate(local) - o).normalize_or_zero());
    let v = |v: Vec3| v3(v.x, v.y, v.z);
    // The client's free placement on a block's surface: onterrain with the block as entity.
    CreateBuilding {
        onterrain: true,
        ..on_socket(block, id_of(target), 0, v(local), v(lo), v(ld))
    }
}

/// A cupboard on the middle of foundation `f`: (its id, the packets).
pub fn cupboard(b: &mut Builder, f: &rsf_proto::generated::protobuf::Entity) -> (u64, Vec<Packet>) {
    let held = b.hold("cupboard.tool");
    let m = on_entity(b, CUPBOARD, f, pv3(0.0, 0.0, 0.0));
    let ps = b.place(held, &m);
    let tc = snapshot(&ps, CUPBOARD).unwrap_or_else(|| panic!("no cupboard: {:?}", commands(&ps)));
    (id_of(&tc), ps)
}

/// The last `buildingPrivilege` of entity `id` among `ps`.
pub fn privilege_of(ps: &[Packet], id: u64) -> Option<BuildingPrivilege> {
    ps.iter().rev().find_map(|p| match p {
        Packet::Entities(e) if id_of(&e.entity) == id => {
            e.entity.building_privilege.as_deref().cloned()
        }
        _ => None,
    })
}

fn users(bp: &BuildingPrivilege) -> Vec<u64> {
    bp.users.iter().map(|u| u.userid).collect()
}

pub fn entity(b: &Builder, id: u64) -> Option<Entity> {
    b.h.sim
        .world()
        .resource::<crate::entity::NetIndex>()
        .0
        .get(&crate::entity::NetId(id))
        .copied()
}

#[test]
fn a_deployed_cupboard_authorizes_its_deployer() {
    let mut b = builder(0.0, 0.0, &[]);
    b.give_main("wood", 50);
    let f = foundation(&mut b);
    let (tc, ps) = cupboard(&mut b, &f);
    // The spawn snapshot predates OnDeployed; the next network tick carries the deployer.
    let first = snapshot(&ps, CUPBOARD).unwrap().building_privilege.unwrap();
    assert!(!first.client_authed && first.users.is_empty());
    assert_eq!(
        (first.upkeep_period_minutes, first.cost_fraction),
        (1440.0, 0.1)
    );
    let bp = ps
        .iter()
        .find_map(|p| match p {
            Packet::Entities(e) if id_of(&e.entity) == tc => e
                .entity
                .building_privilege
                .as_deref()
                .filter(|b| !b.users.is_empty())
                .cloned(),
            _ => None,
        })
        .expect("an update with the deployer");
    assert!(bp.client_authed && bp.client_any_authed);
    assert_eq!(users(&bp), vec![ME]);
    assert_eq!((bp.group_auth_count, bp.group_upkeep_multiplier), (1, 1.0));
    // A fresh pooled PlayerNameID has no username; a reused one carries "".
    assert_eq!(bp.users[0].username, None);
    let tce = entity(&b, tc).unwrap();
    let w = b.h.sim.world();
    assert_eq!(
        crate::privilege::lookup::building_id(w, tce),
        w.get::<crate::building::Decay>(entity(&b, id_of(&f)).unwrap())
            .unwrap()
            .building_id
    );
    // DelayedUpdate, 1 s after the auth change.
    let out = b.h.advance(Duration::from_millis(1100));
    let bp = privilege_of(&packets(&out, 1), tc).expect("delayed update");
    assert_eq!(bp.users[0].username.as_deref(), Some(""));
}

#[test]
fn authorize_deauthorize_clear_keep_vanillas_list() {
    // Within IsVisible(3) of the cupboard.
    let mut b = builder(1.5, 0.0, &[]);
    b.give_main("wood", 50);
    let f = foundation(&mut b);
    let (tc, _) = cupboard(&mut b, &f);
    let bp = privilege_of(
        &rpc(&mut b, tc, ADD_AUTHORIZE, 42u64.to_le_bytes().to_vec()),
        tc,
    )
    .unwrap();
    assert_eq!((users(&bp), bp.group_auth_count), (vec![ME, 42], 2));
    // Not authed: the list is not sent, only that someone is.
    let bp = privilege_of(&rpc(&mut b, tc, REMOVE_SELF_AUTHORIZE, Vec::new()), tc).unwrap();
    assert!(!bp.client_authed && bp.client_any_authed && bp.users.is_empty());
    assert_eq!(
        bp.group_auth_count, 2,
        "a deauthed player stays in the group window"
    );
    // HashSet order: the freed first slot is reused.
    let bp = privilege_of(
        &rpc(&mut b, tc, ADD_AUTHORIZE, ME.to_le_bytes().to_vec()),
        tc,
    )
    .unwrap();
    assert_eq!(users(&bp), vec![ME, 42]);
    let bp = privilege_of(&rpc(&mut b, tc, CLEAR_LIST, Vec::new()), tc).unwrap();
    assert!(!bp.client_authed && !bp.client_any_authed && bp.users.is_empty());
    assert_eq!(bp.group_auth_count, 2);
}

#[test]
fn building_blocked_inside_anothers_privilege_until_authorized() {
    let mut b = builder(1.5, 0.0, &[]);
    b.give_main("wood", 500);
    let f = foundation(&mut b);
    let (tc, _) = cupboard(&mut b, &f);
    rpc(&mut b, tc, CLEAR_LIST, Vec::new());
    let (fp, fq) = pose(&f);
    let held = b.hold("building.planner");
    let wall = aim_socket(
        &b,
        WALL,
        id_of(&f),
        "foundation/sockets/wall-female/1",
        fp,
        fq,
        pv3(0.0, 0.0, -1.5),
    );
    let ps = b.place(held, &wall);
    assert!(snapshot(&ps, WALL).is_none());
    let toast = "gametip.showtoast_translated \"5\" \"error_buildpermission\" \"You don't have permission to build here\" \"False\"";
    assert!(
        commands(&ps).iter().any(|c| c == toast),
        "{:?}",
        commands(&ps)
    );
    // The hammer is refused too: no upgrade, no demolish.
    let mut args = 1i32.to_le_bytes().to_vec();
    args.extend(0u64.to_le_bytes());
    let fid = id_of(&f);
    rpc(
        &mut b,
        fid,
        crate::building::hammer::DO_UPGRADE_TO_GRADE,
        args,
    );
    let fe = entity(&b, fid).unwrap();
    assert_eq!(
        b.h.sim
            .world()
            .get::<crate::building::Block>(fe)
            .unwrap()
            .grade,
        0
    );
    rpc(
        &mut b,
        fid,
        crate::building::demolish::DO_DEMOLISH,
        Vec::new(),
    );
    assert!(entity(&b, fid).is_some(), "demolished while blocked");
    rpc(&mut b, tc, ADD_AUTHORIZE, ME.to_le_bytes().to_vec());
    let ps = b.place(held, &wall);
    assert!(snapshot(&ps, WALL).is_some(), "{:?}", commands(&ps));
}

#[test]
fn demolish_needs_an_authorizing_cupboard() {
    let mut b = builder(0.0, 0.0, &[]);
    b.give_main("wood", 50);
    let f = foundation(&mut b);
    let fid = id_of(&f);
    rpc(
        &mut b,
        fid,
        crate::building::demolish::DO_DEMOLISH,
        Vec::new(),
    );
    assert!(
        entity(&b, fid).is_some(),
        "no cupboard: IsBuildingAuthed is false"
    );
    cupboard(&mut b, &f);
    rpc(
        &mut b,
        fid,
        crate::building::demolish::DO_DEMOLISH,
        Vec::new(),
    );
    assert!(entity(&b, fid).is_none());
}

#[test]
fn a_second_cupboard_in_the_privilege_is_refused() {
    let mut b = builder(0.0, 0.0, &[]);
    b.give_main("wood", 50);
    let f = foundation(&mut b);
    let (tc, _) = cupboard(&mut b, &f);
    let held = b.hold("cupboard.tool");
    // West of the middle: the terrain rises eastward over the foundation's top.
    let m = on_entity(&b, CUPBOARD, &f, pv3(-0.6, 0.0, 0.6));
    let ps = b.place(held, &m);
    assert!(snapshot(&ps, CUPBOARD).is_none());
    let c = commands(&ps);
    assert!(
        c.iter().any(|c| c.contains("error_stackprivilege")),
        "{c:?} {:?}",
        eyes(&b)
    );
    assert!(entity(&b, tc).is_some());
}
