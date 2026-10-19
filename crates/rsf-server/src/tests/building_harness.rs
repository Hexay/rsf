//! Placement on the harness: a joined, awake player given items and holding a planner, sending
//! `DoPlace` with a `CreateBuilding` as the client builds it.

use std::time::Duration;

use bevy_ecs::prelude::Entity;
use rsf_net::{Packet, Payload, RpcMessage};
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{CreateBuilding, Entity as ProtoEntity};
use rsf_proto::generated::unityengine::{Ray, Vector3};

use super::harness::*;
use crate::building::planner::DO_PLACE;
use crate::entity::groups::SubscriberIndex;
use crate::entity::inventory::{PlayerInventory, create_item, update_active_item};
use crate::entity::{NetId, NetIndex, Networkable};
use crate::item::moves::{BELT, MAIN};
use crate::net::{ConnId, NetCommand};
use crate::truth::ItemDefinitions;

pub fn v3(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3 { x, y, z }
}

pub struct Builder {
    pub h: Harness,
}

impl Builder {
    /// Player 1 joined at its spawn and awake (a JUMP tick).
    pub fn new(mut h: Harness) -> Self {
        h.join(1, 7);
        let pos = {
            let w = h.sim.world();
            let e = w.resource::<SubscriberIndex>().0[&ConnId(1)];
            w.get::<crate::entity::Transform>(e).unwrap().position
        };
        h.wake(1, pos);
        // Past `TriggeredMovementAntiHack`'s 1 s from a never-set violation time (0).
        h.advance(Duration::from_millis(1500));
        Self { h }
    }

    /// The player of connection 1 (its net id follows a loaded save's highest uid).
    pub fn player(&self) -> Entity {
        self.h.sim.world().resource::<SubscriberIndex>().0[&ConnId(1)]
    }

    /// `ItemManager.CreateByName` into `container` (main or belt), its held entity owned; the uid
    /// and held entity id.
    pub fn give(&mut self, shortname: &str, amount: i32, container: usize) -> (u64, u64) {
        let player = self.player();
        let w = self.h.sim.world_mut();
        let mut item = create_item(w, shortname).unwrap();
        item.amount = amount;
        let (uid, held) = (item.uid, item.held_entity);
        w.resource_scope(|w, defs: bevy_ecs::prelude::Mut<ItemDefinitions>| {
            let mut inv = w.get_mut::<PlayerInventory>(player).unwrap();
            inv.containers.give(&defs, item, Some(container)).unwrap();
        });
        if held != 0 {
            crate::entity::held::set_owner_player(w, NetId(held), player);
        }
        (uid, held)
    }

    pub fn give_main(&mut self, shortname: &str, amount: i32) -> u64 {
        self.give(shortname, amount, MAIN).0
    }

    /// A planner item in the belt, made the active item; its held entity id.
    pub fn hold(&mut self, shortname: &str) -> u64 {
        let (uid, held) = self.give(shortname, 1, BELT);
        let player = self.player();
        update_active_item(self.h.sim.world_mut(), player, uid);
        self.h.advance(Duration::from_millis(100));
        held
    }

    pub fn amount(&self, itemid: i32) -> i32 {
        let w = self.h.sim.world();
        crate::building::pay::get_amount(w.get::<PlayerInventory>(self.player()).unwrap(), itemid)
    }

    /// `DoPlace` on `held`, then 0.2 s: every packet sent to the player.
    pub fn place(&mut self, held: u64, msg: &CreateBuilding) -> Vec<Packet> {
        let rpc = RpcMessage {
            entity: held,
            name_id: DO_PLACE,
            args: msg.to_bytes().unwrap(),
        };
        let mut out: Vec<NetCommand> = self.h.send(1, rpc.encode().unwrap());
        out.extend(self.h.advance(Duration::from_millis(200)));
        packets(&out, 1)
    }

    /// Entities with this prefab, by id.
    pub fn spawned(&self, prefab: u32) -> Vec<(u64, Entity)> {
        let w = self.h.sim.world();
        let mut v: Vec<_> = w
            .resource::<NetIndex>()
            .0
            .iter()
            .filter(|(_, e)| {
                w.get::<Networkable>(**e)
                    .is_some_and(|n| n.prefab_id == prefab)
            })
            .map(|(id, e)| (id.0, *e))
            .collect();
        v.sort_unstable_by_key(|x| x.0);
        v
    }
}

/// A `CreateBuilding` aimed at a world point (no entity).
pub fn on_terrain(
    block: u32,
    position: Vector3,
    normal: Vector3,
    origin: Vector3,
    dir: Vector3,
) -> CreateBuilding {
    CreateBuilding {
        block_id: block,
        onterrain: true,
        position,
        normal,
        ray: Ray {
            origin,
            direction: dir,
        },
        ..Default::default()
    }
}

/// A `CreateBuilding` onto `socket` (pooled name id) of entity `target`, values entity-local.
pub fn on_socket(
    block: u32,
    target: u64,
    socket: u32,
    local_pos: Vector3,
    local_origin: Vector3,
    local_dir: Vector3,
) -> CreateBuilding {
    CreateBuilding {
        block_id: block,
        entity: NetworkableId(target),
        socket,
        position: local_pos,
        normal: v3(0.0, 1.0, 0.0),
        ray: Ray {
            origin: local_origin,
            direction: local_dir,
        },
        ..Default::default()
    }
}

/// The first snapshot of a spawned prefab among `ps`.
pub fn snapshot(ps: &[Packet], prefab: u32) -> Option<ProtoEntity> {
    ps.iter().find_map(|p| match p {
        Packet::Entities(e)
            if e.entity
                .base_networkable
                .as_ref()
                .is_some_and(|b| b.prefab_id == prefab) =>
        {
            Some(e.entity.clone())
        }
        _ => None,
    })
}

/// The console commands sent (`note.inv …`, `gametip.showtoast_translated …`).
pub fn commands(ps: &[Packet]) -> Vec<String> {
    ps.iter()
        .filter_map(|p| match p {
            Packet::ConsoleCommandS2C(c) => Some(c.0.clone()),
            _ => None,
        })
        .collect()
}
