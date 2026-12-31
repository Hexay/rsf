//! Base-life helpers on the building fixture: deploying onto a foundation, the client RPCs and
//! MoveItem, a second player, and readers for snapshots, loot updates and console lines.

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::{Packet, Payload, RpcMessage};
use rsf_physics::{Vec3, v3 as pv3};
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, PlayerUpdateLoot};

use super::building::{builder, foundation, id_of};
use super::building_harness::*;
use super::harness::{packets, tick_with};
use super::privilege::{entity, on_entity};
use crate::entity::groups::SubscriberIndex;
use crate::net::ConnId;

/// A builder at (x, h(x), z) with a foundation 4 m east and `wood` wood.
pub fn base(x: f32, z: f32, wood: i32) -> (Builder, ProtoEntity) {
    let mut b = builder(x, z, &[]);
    b.give_main("wood", wood);
    let f = foundation(&mut b);
    (b, f)
}

/// `item` given to the belt as `GiveItem` does (a player-only item gets its held entity) and
/// made active: (its uid, its held entity id).
pub fn hold_item(b: &mut Builder, item: &str) -> (u64, u64) {
    let (uid, _) = b.give(item, 1, crate::item::moves::BELT);
    let player = b.player();
    let w = b.h.sim.world_mut();
    crate::entity::held_parent::on_given_to_player(w, player, uid);
    crate::entity::inventory::update_active_item(w, player, uid);
    b.h.advance(Duration::from_millis(100));
    let w = b.h.sim.world();
    let inv = w.get::<crate::entity::inventory::PlayerInventory>(player).unwrap();
    (uid, inv.containers.item(uid).unwrap().held_entity)
}

/// `item` (a planner item) deployed `offset` from the foundation's pivot: its snapshot.
pub fn deploy(b: &mut Builder, f: &ProtoEntity, item: &str, prefab: u32, offset: Vec3) -> (ProtoEntity, Vec<Packet>) {
    let (_, held) = hold_item(b, item);
    let m = on_entity(b, prefab, f, offset);
    let (ps, logs) = super::guns_fixture::validate_logs(|| b.place(held, &m));
    let s = snapshot(&ps, prefab)
        .unwrap_or_else(|| panic!("no {item}: {:?} {logs:?}", commands(&ps)));
    (s, ps)
}

/// An RPC from connection `conn` on entity `id`, then 0.2 s: what `conn` got.
pub fn rpc_from(b: &mut Builder, conn: u64, id: u64, name_id: u32, args: Vec<u8>) -> Vec<Packet> {
    let m = RpcMessage {
        entity: id,
        name_id,
        args,
    };
    let mut out = b.h.send(conn, m.encode().unwrap());
    out.extend(b.h.advance(Duration::from_millis(200)));
    packets(&out, conn)
}

pub fn rpc(b: &mut Builder, id: u64, name_id: u32, args: Vec<u8>) -> Vec<Packet> {
    rpc_from(b, 1, id, name_id, args)
}

/// `NetWrite.String`.
pub fn string_arg(s: &str) -> Vec<u8> {
    let mut a = (s.len() as u32).to_le_bytes().to_vec();
    a.extend(s.as_bytes());
    a
}

pub fn player_id(b: &Builder, conn: u64) -> u64 {
    let w = b.h.sim.world();
    let e = w.resource::<SubscriberIndex>().0[&ConnId(conn)];
    w.get::<crate::entity::Networkable>(e).unwrap().id.0
}

/// MoveItem of player `conn`'s item `uid` into `container`/`slot`.
pub fn move_item(b: &mut Builder, conn: u64, uid: u64, container: u64, slot: i8, amount: u32) -> Vec<Packet> {
    let mut a = uid.to_le_bytes().to_vec();
    a.extend(container.to_le_bytes());
    a.push(slot as u8);
    a.extend(amount.to_le_bytes());
    a.extend(0i32.to_le_bytes());
    let id = player_id(b, conn);
    rpc_from(b, conn, id, crate::entity::rpc_inventory::MOVE_ITEM, a)
}

/// Joins connection 2 (userid 8) at `at`, awake: its player.
pub fn second_player(b: &mut Builder, at: crate::math::Vec3) -> Entity {
    b.h.join(2, 8);
    let e = b.h.sim.world().resource::<SubscriberIndex>().0[&ConnId(2)];
    let spawn = b.h.sim.world().get::<crate::entity::Transform>(e).unwrap().position;
    let mut s = rsf_net::TickStream::default();
    let jump = crate::entity::player::buttons::JUMP;
    b.h.send(2, tick_with(&mut s, spawn, crate::math::Vec3::ZERO, jump));
    b.h.advance(Duration::from_millis(1500));
    stand(b, 2, at);
    e
}

/// The last snapshot of entity `id` among `ps`.
pub fn last_of(ps: &[Packet], id: u64) -> Option<ProtoEntity> {
    ps.iter().rev().find_map(|p| match p {
        Packet::Entities(e) if id_of(&e.entity) == id => Some(e.entity.clone()),
        _ => None,
    })
}

pub fn flags_of(e: &ProtoEntity) -> i32 {
    e.base_entity.as_deref().map_or(0, |b| b.flags)
}

/// The world flags of entity `id`.
pub fn world_flags(b: &Builder, id: u64) -> i32 {
    let e = entity(b, id).unwrap();
    crate::base::flags::get(b.h.sim.world(), e)
}

/// RPCs named `name` among `ps`.
pub fn rpcs<'a>(ps: &'a [Packet], b: &Builder, name: &str) -> Vec<&'a RpcMessage> {
    let id = b.h.sim.world().resource::<crate::truth::StringPool>().get(name);
    ps.iter()
        .filter_map(|p| match p {
            Packet::RpcMessage(r) if r.name_id == id => Some(&**r),
            _ => None,
        })
        .collect()
}

/// How many `UpdatedItemContainer` are among `ps`.
pub fn container_updates(ps: &[Packet]) -> usize {
    ps.iter().filter(|p| matches!(p, Packet::RpcMessage(r) if r.name_id == crate::entity::inventory::UPDATED_ITEM_CONTAINER)).count()
}

/// The last `UpdateLoot` among `ps`.
pub fn last_loot(ps: &[Packet], b: &Builder) -> Option<PlayerUpdateLoot> {
    rpcs(ps, b, "UpdateLoot")
        .last()
        .map(|r| PlayerUpdateLoot::decode(&r.args, rsf_proto::Limits::NONE).unwrap())
}

/// Effects run (`Effect` packets) by pooled name.
pub fn effects(ps: &[Packet], b: &Builder) -> Vec<String> {
    let pool = b.h.sim.world().resource::<crate::truth::StringPool>();
    ps.iter()
        .filter_map(|p| match p {
            Packet::Effect(e) => Some(pool.name(e.0.pooledstringid).to_owned()),
            _ => None,
        })
        .collect()
}

pub fn advance(b: &mut Builder, ms: u64) -> Vec<Packet> {
    let out = b.h.advance(Duration::from_millis(ms));
    packets(&out, 1)
}

pub fn origin_offset() -> Vec3 {
    pv3(0.0, 0.0, 0.0)
}

/// A wooden door in a doorway on the foundation's wall socket 1: (the door's snapshot, a
/// standing point 1.2 m outside it on the terrain).
pub fn door(b: &mut Builder, f: &ProtoEntity) -> (ProtoEntity, crate::math::Vec3) {
    use super::building::{aim_socket, pose};
    use super::building_fixture::{DOOR, DOORWAY};
    let (fp, fq) = pose(f);
    let held = b.hold("building.planner");
    let m = aim_socket(b, DOORWAY, id_of(f), "foundation/sockets/wall-female/1", fp, fq, pv3(0.0, 0.0, -1.5));
    let dw = snapshot(&b.place(held, &m), DOORWAY).expect("doorway");
    let (dp, dq) = pose(&dw);
    let held = b.hold("door.hinged.wood");
    let m = aim_socket(b, DOOR, id_of(&dw), "wall.doorway/sockets/doorway-female/1", dp, dq, pv3(0.0, 1.0, 0.0));
    let d = snapshot(&b.place(held, &m), DOOR).expect("door");
    let (p, _) = pose(&d);
    let away = pv3(p.x - fp.x, 0.0, p.z - fp.z).normalize_or_zero();
    let out = p + away * 1.2;
    (d, crate::math::Vec3::new(out.x, super::building::h(out.x), out.z))
}

/// Moves connection `conn`'s player to `at` (admin teleport: the AntiHack state follows).
pub fn stand(b: &mut Builder, conn: u64, at: crate::math::Vec3) {
    let w = b.h.sim.world_mut();
    let e = w.resource::<SubscriberIndex>().0[&ConnId(conn)];
    crate::entity::antihack::teleport(w, e, at);
    b.h.advance(Duration::from_millis(100));
}
