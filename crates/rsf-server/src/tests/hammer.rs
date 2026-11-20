//! The hammer on the building fixture: `DoUpgradeToGrade` (costs, health, skin colliders, the
//! upgrade effect), `DoRotation` and `DoDemolish` inside and after their windows, and a collapse
//! after demolishing a support. Vanilla's hammer RPCs don't check the held item.

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::{Packet, Payload, RpcMessage};
use rsf_physics::{QueryFilter, v3 as pv3};
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::building::{aim, aim_socket, builder, foundation, h, id_of, pose};
use super::building_fixture::*;
use super::building_harness::*;
use super::harness::packets;
use crate::building::Placed;
use crate::building::block::flags;
use crate::building::demolish::{DO_DEMOLISH, DO_IMMEDIATE_DEMOLISH};
use crate::building::hammer::{DO_ROTATION, DO_UPGRADE_TO_GRADE};
use crate::entity::player::{Player, flags as player_flags};
use crate::entity::{NetId, NetIndex};

const STONES: i32 = -2_099_697_608;

/// A hammer RPC on entity `id`, then 0.2 s: every packet sent to the player.
fn hammer(b: &mut Builder, id: u64, name_id: u32, args: Vec<u8>) -> Vec<Packet> {
    let rpc = RpcMessage {
        entity: id,
        name_id,
        args,
    };
    let mut out = b.h.send(1, rpc.encode().unwrap());
    out.extend(b.h.advance(Duration::from_millis(200)));
    packets(&out, 1)
}

fn upgrade(b: &mut Builder, id: u64, grade: i32) -> Vec<Packet> {
    let mut args = grade.to_le_bytes().to_vec();
    args.extend(0u64.to_le_bytes());
    hammer(b, id, DO_UPGRADE_TO_GRADE, args)
}

fn entity(b: &Builder, id: u64) -> Option<Entity> {
    b.h.sim
        .world()
        .resource::<NetIndex>()
        .0
        .get(&NetId(id))
        .copied()
}

fn update_of(ps: &[Packet], id: u64) -> Option<ProtoEntity> {
    ps.iter().rev().find_map(|p| match p {
        Packet::Entities(e) if id_of(&e.entity) == id => Some(e.entity.clone()),
        _ => None,
    })
}

/// The args of an RPC named `name` on `id`.
fn rpc_args(ps: &[Packet], id: u64, name: &str) -> Option<Vec<u8>> {
    let name = pooled(name);
    ps.iter().find_map(|p| match p {
        Packet::RpcMessage(r) if r.entity == id && r.name_id == name => Some(r.args.clone()),
        _ => None,
    })
}

/// Ends `id`'s rotate and/or demolish window now (the `Stop…` invokes fire next frame).
fn expire(b: &mut Builder, id: u64, rotate: bool, demolish: bool) {
    let e = entity(b, id).unwrap();
    let w = b.h.sim.world_mut();
    let now = w.resource::<crate::sim::SimTime>().seconds();
    let mut p = w.get_mut::<Placed>(e).unwrap();
    if rotate {
        p.stop_rotatable_at = Some(now);
    }
    if demolish {
        p.stop_demolishable_at = Some(now);
    }
    // Long enough that the flag change's own update is out whatever the update-tick phase draw.
    b.h.advance(Duration::from_millis(500));
}

fn flags_of(b: &Builder, id: u64) -> i32 {
    b.h.sim
        .world()
        .get::<Placed>(entity(b, id).unwrap())
        .unwrap()
        .flags
}

#[test]
fn twig_to_wood_to_stone_pays_and_heals_to_each_grade() {
    let mut b = builder(0.0, 0.0, &[]);
    b.give_main("wood", 250);
    b.give_main("stones", 300);
    let f = id_of(&foundation(&mut b));
    let ps = upgrade(&mut b, f, 1);
    // PayForUpgrade's concatenated command: no quoted arguments.
    assert!(
        commands(&ps).contains(&format!("note.inv {WOOD} -200")),
        "{:?}",
        commands(&ps)
    );
    assert_eq!(b.amount(WOOD), 0);
    let fx = [1i32.to_le_bytes().as_slice(), &0u64.to_le_bytes()].concat();
    assert_eq!(rpc_args(&ps, f, "doupgradeeffect"), Some(fx));
    let s = update_of(&ps, f).expect("network update");
    assert_eq!(s.building_block.as_deref().unwrap().grade, 1);
    assert_eq!(s.base_combat.as_deref().unwrap().health, 250.0);
    let ps = upgrade(&mut b, f, 2);
    assert!(commands(&ps).contains(&format!("note.inv {STONES} -300")));
    assert_eq!(b.amount(STONES), 0);
    let s = update_of(&ps, f).unwrap();
    assert_eq!(s.building_block.as_deref().unwrap().grade, 2);
    assert_eq!(s.base_combat.as_deref().unwrap().health, 500.0);
    // The stone skin's collider replaced the twig one.
    let w = b.h.sim.world();
    let e = entity(&b, f).unwrap();
    let handles = &w
        .get::<crate::entity::colliders::EntityColliders>(e)
        .unwrap()
        .0;
    assert_eq!(handles.len(), 1);
    let hit = w
        .resource::<crate::physics::Physics>()
        .world
        .raycast(
            pv3(4.0, 20.0, 0.0),
            pv3(0.0, -1.0, 0.0),
            30.0,
            &QueryFilter::mask(1 << 21),
        )
        .unwrap();
    assert!((hit.point.y - h(4.0)).abs() < 1e-3);
}

#[test]
fn an_unaffordable_or_backward_upgrade_does_nothing() {
    let mut b = builder(0.0, 0.0, &[]);
    b.give_main("wood", 249);
    let f = id_of(&foundation(&mut b));
    // CanAffordUpgrade fails silently: no toast, no effect, no payment, no update.
    let ps = upgrade(&mut b, f, 1);
    assert!(commands(&ps).is_empty(), "{:?}", commands(&ps));
    assert!(rpc_args(&ps, f, "doupgradeeffect").is_none() && update_of(&ps, f).is_none());
    assert_eq!(b.amount(WOOD), 199);
    // The same grade and skin is no upgrade (HasUpgradePrivilege).
    let ps = upgrade(&mut b, f, 0);
    assert!(commands(&ps).is_empty() && rpc_args(&ps, f, "doupgradeeffect").is_none());
}

/// A foundation (with a cupboard, placed before the wall hides its middle) and a wall on its
/// first wall socket; (foundation, wall id).
fn foundation_and_wall(b: &mut Builder, cupboard: bool) -> (ProtoEntity, u64) {
    b.give_main("wood", 100);
    let f = foundation(b);
    if cupboard {
        super::privilege::cupboard(b, &f);
    }
    let (fp, fq) = pose(&f);
    let held = b.hold("building.planner");
    let socket = "foundation/sockets/wall-female/1";
    let m = aim_socket(b, WALL, id_of(&f), socket, fp, fq, pv3(0.0, 0.0, -1.5));
    let ps = b.place(held, &m);
    let w = snapshot(&ps, WALL).unwrap_or_else(|| panic!("no wall: {:?}", commands(&ps)));
    b.h.advance(Duration::from_millis(100));
    (f, id_of(&w))
}

#[test]
fn a_wall_turns_inside_its_window_and_not_after() {
    let mut b = builder(0.0, 0.0, &[]);
    let (_, w) = foundation_and_wall(&mut b, false);
    assert_ne!(flags_of(&b, w) & flags::CAN_ROTATE, 0);
    let before = crate::entity::bounds::rotation_of(b.h.sim.world(), entity(&b, w).unwrap());
    let ps = hammer(&mut b, w, DO_ROTATION, Vec::new());
    let after = pose(&update_of(&ps, w).expect("rotation update")).1;
    // rotationAmount (0, 180, 0): the wall faces the other way about its own up.
    let fwd = |q: rsf_physics::Quat| q.rotate(pv3(0.0, 0.0, 1.0));
    assert!(
        (fwd(after) + fwd(before)).length() < 1e-4,
        "{before:?} → {after:?}"
    );
    assert!(rpc_args(&ps, w, "refreshskin").is_some());
    // Still linked to its foundation and supported after the turn.
    let s =
        b.h.sim
            .world()
            .get::<crate::stability::Stability>(entity(&b, w).unwrap())
            .unwrap()
            .cached_stability;
    assert!((s - 0.7).abs() < 1e-6, "{s}");
    expire(&mut b, w, true, false);
    assert_eq!(flags_of(&b, w) & flags::CAN_ROTATE, 0);
    let ps = hammer(&mut b, w, DO_ROTATION, Vec::new());
    assert!(update_of(&ps, w).is_none() && rpc_args(&ps, w, "refreshskin").is_none());
}

#[test]
fn demolish_inside_the_window_gibs_and_is_refused_after() {
    super::harness::steam_clients();
    let mut b = builder(0.0, 0.0, &[]);
    b.give_main("wood", 100);
    let fs = foundation(&mut b);
    let f = id_of(&fs);
    // HasDemolishPrivilege: an authorising cupboard on the building.
    super::privilege::cupboard(&mut b, &fs);
    let held = b.hold("building.planner");
    let m = aim(
        &b,
        FOUNDATION,
        // Within MaxDistance(3) of the eyes (at x = -4 the bounds are 3.02 m away).
        pv3(-3.5, h(-3.5), 0.0),
        pv3(0.0, 1.0, 0.0),
        0.0,
    );
    let g = id_of(&snapshot(&b.place(held, &m), FOUNDATION).expect("second foundation"));
    expire(&mut b, g, false, true);
    assert_eq!(flags_of(&b, g) & flags::DEMOLISH, 0);
    hammer(&mut b, g, DO_DEMOLISH, Vec::new());
    assert!(entity(&b, g).is_some(), "demolished after its window");
    // DoImmediateDemolish ignores the window, but only for admins.
    hammer(&mut b, g, DO_IMMEDIATE_DEMOLISH, Vec::new());
    assert!(entity(&b, g).is_some(), "a player demolished immediately");
    let player = b.player();
    let mut p = b.h.sim.world_mut().get_mut::<Player>(player).unwrap();
    p.flags |= player_flags::IS_ADMIN;
    hammer(&mut b, g, DO_IMMEDIATE_DEMOLISH, Vec::new());
    assert!(entity(&b, g).is_none());
    let ps = hammer(&mut b, f, DO_DEMOLISH, Vec::new());
    assert!(entity(&b, f).is_none());
    assert!(ps.iter().any(|p| matches!(
        p,
        Packet::EntityDestroy(d) if d.id == f && d.mode == rsf_net::DestroyMode::GIB
    )));
}

#[test]
fn demolishing_the_foundation_collapses_its_wall() {
    let mut b = builder(0.0, 0.0, &[]);
    let (fs, w) = foundation_and_wall(&mut b, true);
    let f = id_of(&fs);
    hammer(&mut b, f, DO_DEMOLISH, Vec::new());
    assert!(entity(&b, f).is_none());
    b.h.advance(Duration::from_millis(500));
    assert!(entity(&b, w).is_none(), "the unsupported wall stands");
}
