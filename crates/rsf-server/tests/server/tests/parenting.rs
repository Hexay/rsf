//! Player parenting (`crate::parent`): local tick space, the wire, following, the unparent pauses.

use bevy_ecs::prelude::*;
use rsf_net::{Packet, TickStream};
use rsf_proto::generated::global::{InputMessage, ModelState, NetworkableId, PlayerTick};

use super::harness::*;
use crate::entity::antihack::AntiHack;
use crate::entity::groups::SubscriberIndex;
use crate::entity::{NetId, Networkable, Transform};
use crate::math::Vec3;
use crate::net::ConnId;

const PARENT_ID: u64 = 900_001;

fn player(h: &Harness, conn: u64) -> Entity {
    h.sim.world().resource::<SubscriberIndex>().0[&ConnId(conn)]
}

fn position_of(h: &Harness, e: Entity) -> Vec3 {
    h.sim.world().get::<Transform>(e).unwrap().position
}

fn near(a: Vec3, b: Vec3) -> bool {
    (a.x - b.x).abs() < 1e-4 && (a.y - b.y).abs() < 1e-4 && (a.z - b.z).abs() < 1e-4
}

fn parented_tick(stream: &mut TickStream, local: Vec3, parent: u64) -> Vec<u8> {
    let t = PlayerTick {
        input_state: Some(Box::new(InputMessage::default())),
        position: local.proto(),
        model_state: Some(Box::new(ModelState::default())),
        eye_pos: local.proto(),
        parent_id: NetworkableId(parent),
        delta_ms: 100,
        ..Default::default()
    };
    stream.encode(&t).unwrap()
}

/// A awake at its spawn, parented to a bare entity 2 m east of it.
fn setup() -> (Harness, TickStream, Entity, Entity, Vec3) {
    let mut h = Harness::new();
    h.join(1, 11);
    h.join(2, 22);
    h.advance(NET);
    let a = player(&h, 1);
    let spawn = position_of(&h, a);
    let (s, _) = h.wake(1, spawn);
    h.wake(2, spawn);
    h.advance(NET);
    let at = Vec3::new(spawn.x + 2.0, spawn.y, spawn.z);
    let w = h.sim.world_mut();
    let host = w
        .spawn((
            Networkable { id: NetId(PARENT_ID), prefab_id: 0, group: None, creation_frame: 0 },
            Transform { position: at, rotation: Vec3::ZERO },
        ))
        .id();
    crate::parent::set_parent(w, a, Some(host));
    (h, s, a, host, spawn)
}

/// out/boat-motion/det3: a floor turned 90° under a boat turned by an ulp or so. Vanilla writes its localScale, and its shapes
/// have lossyScale 1 + 1 ulp.
#[test]
fn a_reparented_entity_gets_vanillas_local_scale() {
    use crate::entity::bounds::{StoredRotation, local_scale, scale_of};
    let mut h = Harness::new();
    let w = h.sim.world_mut();
    let mut turned = |id, q: [u32; 4]| {
        let [x, y, z, r] = q.map(f32::from_bits);
        let stored = StoredRotation::new(rsf_physics::quat(x, y, z, r));
        let tf = Transform { position: Vec3::ZERO, rotation: stored.euler };
        w.spawn((Networkable { id: NetId(id), prefab_id: 0, group: None, creation_frame: 0 }, tf, stored)).id()
    };
    let floor = turned(PARENT_ID + 1, [0, 0x3f35_04f4, 0, 0x3f35_04f2]);
    let boat = turned(PARENT_ID, [0, 0x33bb_bd2e, 0, 0x3f80_0000]);
    let x = |w: &World| [local_scale(w, floor).x.to_bits(), scale_of(w, floor).x.to_bits()];
    crate::children::parenting::set_parent(w, floor, Some(boat), 0, true, false);
    assert_eq!(x(w), [0x3f7f_fffe, 0x3f80_0001]);
    crate::children::parenting::set_parent(w, floor, Some(boat), 0, true, false);
    assert_eq!(x(w), [0x3f7f_fffe, 0x3f80_0001], "the same parent again changes nothing");
    crate::children::parenting::set_parent(w, floor, None, 0, true, false);
    assert_eq!(x(w), [0x3f80_0001; 2], "freed: the old lossyScale");
}

/// out/botfarm/accept-silent-v2, a player teleported while on a tugboat: told the target, then put where the boat's Transform reads it back.
#[test]
fn a_teleport_off_a_parent_lands_where_the_parents_space_reads_it_back() {
    let (mut h, _, a, host, _) = setup();
    let to = Vec3::new(440.0, 9.750_955, 362.0);
    let w = h.sim.world_mut();
    *w.get_mut::<Transform>(host).unwrap() = Transform { position: Vec3::new(-523.7, 1.37, -611.3), rotation: Vec3::new(1.3, 77.7, -0.6) };
    let local = crate::parent::to_local(w, host, to.into());
    let back: Vec3 = crate::parent::to_world(w, host, local).into();
    assert_ne!(back, to, "this pose rounds");
    crate::entity::antihack::teleport(w, a, to);
    assert_eq!(position_of(&h, a), back);
    crate::parent::set_parent(h.sim.world_mut(), a, None);
    assert_eq!(position_of(&h, a), back);
    let path = h.sim.world().get::<AntiHack>(a).unwrap().state.path.points().to_vec();
    assert!(path.iter().all(|&p| (p - rsf_physics::Vec3::from(to)).length() < 1e-3), "{path:?}");
    assert!(path.iter().any(|&p| Vec3::from(p) != back), "the path leaves through the matrix: {path:?}");
}

/// out/botfarm/accept-everyday-v6e #50, a player teleported out of a balloon's basket: vanilla's position under the balloon,
/// in the snapshot once out, and forced from the tick path. The wire has the balloon's rotation as angles only; every
/// quaternion that shows them and gives the first position gives the second too, this one all three.
#[test]
fn a_teleport_out_of_a_balloon_gives_vanillas_three_positions() {
    use crate::entity::bounds::StoredRotation;
    let vec = |v: [u32; 3]| Vec3::new(f32::from_bits(v[0]), f32::from_bits(v[1]), f32::from_bits(v[2]));
    let of = |v: Vec3| [v.x, v.y, v.z].map(f32::to_bits);
    let [x, y, z, r] = [0x3a84_234c, 0x3f7f_5b27, 0xbd90_73cf, 0xbbe3_fe03].map(f32::from_bits);
    let q = rsf_physics::quat(x, y, z, r);
    let stored = StoredRotation { q, euler: crate::math::unity::euler_angles(q).into() };
    assert_eq!(of(stored.euler), [0x4101_6969, 0x4334_cfc1, 0x3e31_5955]);
    let (mut h, _, a, host, _) = setup();
    let w = h.sim.world_mut();
    w.entity_mut(host).insert((Transform { position: vec([0xc383_009f, 0x40a5_174a, 0x43e5_7e6e]), rotation: stored.euler }, stored));
    crate::entity::antihack::teleport(w, a, vec([0xc36c_0000, 0x406c_07b1, 0x43c8_0000]));
    assert_eq!(of(crate::parent::of(w, a).unwrap().local.into()), [0xc1d6_895d, 0x40db_e27f, 0x4268_f31d]);
    crate::parent::set_parent(w, a, None);
    assert_eq!(of(position_of(&h, a)), [0xc36c_0001, 0x406c_07ae, 0x43c8_0000]);
    let path = h.sim.world().get::<AntiHack>(a).unwrap().state.path.points().to_vec();
    assert_eq!(of((*path.last().unwrap()).into()), [0xc36c_0000, 0x406c_07b0, 0x43c8_0000]);
}

#[test]
fn a_parented_player_moves_in_its_parents_space_and_follows_it() {
    let (mut h, mut s, a, host, spawn) = setup();
    let par = crate::parent::of(h.sim.world(), a).expect("parented");
    assert_eq!(par.uid, PARENT_ID);
    assert!(near(par.local.into(), Vec3::new(-2.0, 0.0, 0.0)));

    let out = h.send(1, tick(&mut s, Vec3::new(spawn.x + 0.5, spawn.y, spawn.z), Vec3::ZERO));
    assert_eq!(position_of(&h, a), spawn, "a tick naming no parent is dropped");
    assert!(names(&packets(&out, 1)).iter().all(|n| !n.contains("ForcePosition")));

    let out = h.send(1, parented_tick(&mut s, Vec3::new(-1.5, 0.0, 0.0), PARENT_ID));
    assert!(near(position_of(&h, a), Vec3::new(spawn.x + 0.5, spawn.y, spawn.z)));
    let seen = packets(&out, 2).into_iter().find_map(|p| match p {
        Packet::EntityPosition(e) if e.id == A_ID => Some((Vec3::from_proto(&e.position), e.parent)),
        _ => None,
    });
    assert_eq!(seen, Some((Vec3::new(-1.5, 0.0, 0.0), Some(PARENT_ID))), "local position + parent id");

    h.sim.world_mut().get_mut::<Transform>(host).unwrap().position.z += 3.0;
    h.advance(NET);
    assert!(near(position_of(&h, a), Vec3::new(spawn.x + 0.5, spawn.y, spawn.z + 3.0)), "follows the parent");
}

/// BaseNetworkable.OnNetworkGroupChange: a player in `children` doesn't inherit, it updates its own group.
#[test]
fn a_boats_own_group_update_takes_its_passenger_along() {
    use crate::entity::invoke_handler::{InvokeHandler, invoke_randomized};
    let (mut h, _, a, host, _) = setup();
    let w = h.sim.world_mut();
    let before = w.get::<Networkable>(a).unwrap().group;
    for e in [a, host] {
        w.get_mut::<Transform>(e).unwrap().position.x += 300.0;
    }
    w.insert_resource(InvokeHandler::default());
    invoke_randomized(w, host, crate::entity::position_net::UPDATE_NETWORK_GROUP, 0.0, -1.0, 0.0);
    crate::entity::invoke_tick::begin_invokes(w);
    crate::entity::invoke_tick::late_update_handlers(w);
    let group = |e| w.get::<Networkable>(e).unwrap().group;
    assert!(group(host).is_some() && group(host) != before, "{:?}", group(host));
    assert_eq!(group(a), group(host));
}

/// hunt-10 s38: a destroyed balloon left its rider's tick path in the balloon's space, so the next
/// tick was "too far" from a point near the origin.
#[test]
fn a_destroyed_parent_returns_the_tick_path_to_world_space() {
    let (mut h, _, a, host, spawn) = setup();
    let w = h.sim.world_mut();
    crate::entity::kill::kill(w, host);
    assert!(crate::parent::of(w, a).is_none());
    let end: Vec3 = w.get::<AntiHack>(a).unwrap().state.path.end().into();
    assert!(near(end, spawn), "path end {end:?}, spawn {spawn:?}");
}

/// BaseEntity.SetParent's SendChildrenNetworkUpdateImmediate: a rider's held items go out right after it.
#[test]
fn a_destroyed_parent_resends_the_riders_children_after_the_rider() {
    const CHILD: u64 = 900_002;
    let (mut h, _, a, host, spawn) = setup();
    let w = h.sim.world_mut();
    let child = w
        .spawn((
            Networkable { id: NetId(CHILD), prefab_id: 0, group: None, creation_frame: 0 },
            Transform { position: spawn, rotation: Vec3::ZERO },
        ))
        .id();
    crate::children::links::relink(w, child, None, Some(a));
    let group = w.get::<Networkable>(a).unwrap().group.unwrap();
    crate::entity::groups::switch_group(w, child, group);
    let rider = w.get::<Networkable>(a).unwrap().id.0;
    h.advance(NET);
    crate::entity::kill::kill(h.sim.world_mut(), host);
    let out = h.advance(NET);
    let sent: Vec<u64> = packets(&out, 2)
        .into_iter()
        .filter_map(|p| match p {
            Packet::Entities(e) => e.entity.base_networkable.as_ref().map(|b| b.uid.0),
            _ => None,
        })
        .filter(|&id| id == rider || id == CHILD)
        .collect();
    assert_eq!(sent, [rider, CHILD]);
}

/// MountPlayer's and DismountPlayer's `SetParent(…, sendImmediate: true)` on a `Parent` seat, through the RPCs.
#[test]
fn mounting_and_dismounting_resend_the_riders_children_after_the_rider() {
    use super::ballista_fixture::{Bal, rpc};
    const CHILD: u64 = 900_003;
    let mut b = Bal::with(|f| f["mountSyncType"] = serde_json::json!("Parent"), true);
    let a = player(&b.h, 1);
    let position = position_of(&b.h, a);
    let w = b.h.sim.world_mut();
    let child = w.spawn((Networkable { id: NetId(CHILD), prefab_id: 0, group: None, creation_frame: 0 }, Transform { position, rotation: Vec3::ZERO })).id();
    crate::children::links::relink(w, child, None, Some(a));
    let (rider, group) = w.get::<Networkable>(a).map(|n| (n.id.0, n.group.unwrap())).unwrap();
    crate::entity::groups::switch_group(w, child, group);
    b.h.advance(NET);
    let resent = |out: &[crate::net::NetCommand]| {
        let sent: Vec<u64> = packets(out, 1)
            .into_iter()
            .filter_map(|p| match p {
                Packet::Entities(e) => e.entity.base_networkable.as_ref().map(|b| b.uid.0),
                _ => None,
            })
            .filter(|&id| id == rider || id == CHILD)
            .collect();
        assert_eq!(sent.windows(2).filter(|s| *s == [rider, CHILD]).count(), 1, "{sent:?}");
    };
    let out = b.mount();
    assert!(b.mounted());
    assert!(crate::vehicle::mount::parent_seat(b.h.sim.world(), a).is_some());
    resent(&out);
    let out = rpc(&mut b, crate::vehicle::mount::RPC_WANTS_DISMOUNT, vec![]);
    assert!(!b.mounted());
    resent(&out);
}

#[test]
fn leaving_a_parent_pauses_the_movement_checks_for_five_seconds() {
    let (mut h, _, a, _, _) = setup();
    let w = h.sim.world_mut();
    crate::parent::unparent(w, a);
    assert!(crate::parent::of(w, a).is_none());
    let ah = &w.get::<AntiHack>(a).unwrap().state;
    assert_eq!(ah.fly.pause_time, 5.0);
    assert_eq!(ah.speed.pause_time, 5.0);
    assert_eq!(ah.player.tick_distance_pausetime, 5.0);
}
