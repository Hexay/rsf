use std::sync::Arc;

use capdiff::session::Pkt;
use rsf_net::{Direction, Entities, Packet, RpcMessage};
use rsf_proto::generated::protobuf::{BaseCombat, BaseEntity, BasePlayer, Entity, PlayerMetabolism};
use rsf_server::entity::rpc::{FINISH_LOADING, START_LOADING};

use super::{SLEEPING, respawn_snapshot};

const USER: u64 = 7;

fn pkt(packet: Packet) -> Pkt {
    Pkt { t: 0.0, dir: Direction::ServerToClient, ty: String::new(), len: 0, raw: Vec::new(), decoded: Some(Arc::new(packet)), shared: false, label: String::new(), unheard: false, frame_t: None, frame_time: None, frame_stamped: false, send_time: None, conn: 0 }
}

fn rpc(name_id: u32) -> Pkt {
    pkt(Packet::RpcMessage(Box::new(RpcMessage { entity: 1, name_id, args: Vec::new() })))
}

fn asleep_at(x: f32) -> Pkt {
    let mut at = BaseEntity::default();
    at.pos.x = x;
    let player = BasePlayer { userid: USER, player_flags: SLEEPING, metabolism: Some(Box::new(PlayerMetabolism::default())), ..Default::default() };
    let entity = Entity { base_entity: Some(Box::new(at)), base_player: Some(Box::new(player)), base_combat: Some(Box::new(BaseCombat::default())), ..Default::default() };
    pkt(Packet::Entities(Box::new(Entities { num: 0, entity })))
}

fn x_of(pk: &[Pkt], fl: usize) -> Option<f32> {
    Some(respawn_snapshot(pk, fl, USER)?.base_entity.as_ref()?.pos.x)
}

#[test]
fn a_respawn_point_is_the_snapshot_before_start_loading() {
    // clocks2-warp-s13: `respawn` and `teleportpos` in one frame, the moved snapshot before FinishLoading
    let pk = [asleep_at(265.0), rpc(START_LOADING), asleep_at(702.0), rpc(FINISH_LOADING)];
    assert_eq!(x_of(&pk, 3), Some(265.0));
}

#[test]
fn a_respawn_point_never_comes_from_the_life_before() {
    let pk = [asleep_at(1.0), rpc(START_LOADING), rpc(FINISH_LOADING), rpc(START_LOADING), asleep_at(2.0), rpc(FINISH_LOADING)];
    assert_eq!(x_of(&pk, 5), Some(2.0));
}
