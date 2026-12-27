//! `Server_OnClientDemoRecordingStateChanged`: an admin's recording client gets the complete snapshot.

use rsf_net::{Packet, Payload, RpcMessage};

use super::harness::*;
use crate::entity::groups::SubscriberIndex;
use crate::entity::player::{Player, flags};
use crate::entity::rpc_server::ids;
use crate::entity::trees::{self, Billboard};
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::math::Vec3;
use crate::net::ConnId;

const MANAGER: u64 = 910_000;
const TREES: u64 = 101;

fn setup(admin: bool) -> (Harness, u64) {
    let mut h = Harness::new();
    h.join(1, 11);
    h.advance(NET);
    let w = h.sim.world_mut();
    let me = w.resource::<SubscriberIndex>().0[&ConnId(1)];
    let mut net = |id: u64, prefab_id: u32, billboard: Option<u32>| {
        let e = w.spawn((Networkable { id: NetId(id), prefab_id, group: None, creation_frame: 0 }, Transform { position: Vec3::ZERO, rotation: Vec3::ZERO })).id();
        if let Some(b) = billboard {
            w.entity_mut(e).insert(Billboard(b));
        }
        w.resource_mut::<NetIndex>().0.insert(NetId(id), e);
    };
    net(MANAGER, trees::TREE_MANAGER_PREFAB, None);
    for (i, id) in (0u32..).zip(MANAGER + 1..=MANAGER + TREES) {
        net(id, 1, Some(i));
    }
    trees::init_tree_grid(w);
    if admin {
        w.get_mut::<Player>(me).unwrap().flags |= flags::IS_ADMIN;
    }
    let id = w.get::<Networkable>(me).unwrap().id.0;
    h.advance(NET);
    (h, id)
}

fn record(h: &mut Harness, me: u64, on: bool) -> Vec<Packet> {
    let msg = RpcMessage { entity: me, name_id: ids::SERVER_ON_CLIENT_DEMO_RECORDING_STATE_CHANGED, args: vec![u8::from(on)] };
    packets(&h.send(1, msg.encode().unwrap()), 1)
}

fn tree_lists(got: &[Packet]) -> usize {
    got.iter().filter(|p| matches!(p, Packet::RpcMessage(r) if r.entity == MANAGER && r.name_id == trees::CLIENT_RECEIVE_TREES)).count()
}

#[test]
fn an_admins_new_recording_gets_the_complete_snapshot() {
    let (mut h, me) = setup(true);
    let got = record(&mut h, me, true);
    let is_me = |p: &Packet| matches!(p, Packet::Entities(e) if e.entity.base_networkable.as_ref().is_some_and(|b| b.uid.0 == me));
    let at = |f: &dyn Fn(&Packet) -> bool| got.iter().position(f).unwrap();
    let mut entered = got.iter().filter_map(|p| if let Packet::GroupEnter(g) = p { Some(g.0) } else { None });
    assert!(is_me(&got[0]), "SendNetworkUpdateImmediate first");
    assert_eq!(entered.next(), Some(0));
    assert!(entered.clone().count() > 0 && entered.all(|g| g != 0), "each subscribed group but the global one");
    let queued = got[1..].iter().position(is_me).unwrap() + 1;
    let first_trees = at(&|p| matches!(p, Packet::RpcMessage(r) if r.name_id == trees::CLIENT_RECEIVE_TREES));
    assert!(queued < first_trees, "SendEntityUpdate sends the queued groups' members at once");
    assert_eq!(tree_lists(&got), 2, "101 trees, 100 to a message");
    assert!(first_trees < at(&|p| matches!(p, Packet::ConsoleReplicatedVars(_))));

    assert_eq!(tree_lists(&record(&mut h, me, true)), 0, "already recording");
    assert_eq!(tree_lists(&record(&mut h, me, false)), 0);
    assert_eq!(tree_lists(&record(&mut h, me, true)), 2, "a second recording");
}

#[test]
fn a_player_who_is_no_admin_gets_none() {
    let (mut h, me) = setup(false);
    assert_eq!(tree_lists(&record(&mut h, me, true)), 0);
}
