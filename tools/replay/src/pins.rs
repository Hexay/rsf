//! Vanilla's bonus spots in a life (ore hotspots, tree X markers), per owner in order, for the
//! server's `rsf.pins` (rsf_server::gather::pins): vanilla places them with `UnityEngine.Random`.

use std::collections::{HashMap, HashSet};

use capdiff::names::Names;
use rsf_net::{Direction, NetReader, Packet};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::PlayerAttack;
use serde::Serialize;

use crate::plan::{Life, Plan};

#[derive(Debug, Serialize)]
pub struct Pin {
    pub node: u64,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
}

pub fn bonus_spots(plan: &Plan, life: &Life, names: &Names) -> Vec<Pin> {
    let mut seen = HashSet::new();
    let mut owner: HashMap<u64, u64> = HashMap::new();
    let mut node = 0;
    let mut out = Vec::new();
    for p in &plan.session.packets {
        match (&p.packet, p.dir) {
            (Some(Packet::RpcMessage(r)), Direction::ClientToServer)
                if names.get(r.name_id) == "playerattack" =>
            {
                let hit = NetReader::new(&r.args)
                    .proto::<PlayerAttack>(Limits::rpc())
                    .ok()
                    .and_then(|a| a.attack)
                    .map_or(0, |a| a.hit_id.0);
                if hit != 0 {
                    node = owner.get(&hit).copied().unwrap_or(hit);
                }
            }
            (Some(Packet::Entities(e)), Direction::ServerToClient) => {
                let Some(n) = &e.entity.base_networkable else { continue };
                let path = names.get(n.prefab_id);
                let bonus = path.contains("/orebonus/") || path.contains("/tree_marking");
                if !seen.insert(n.uid.0) || !bonus {
                    continue;
                }
                owner.insert(n.uid.0, node);
                if p.t < life.finish_loading || p.t >= life.end {
                    continue;
                }
                let b = e.entity.base_entity.as_deref();
                let v = |f: fn(&rsf_proto::generated::protobuf::BaseEntity) -> [f32; 3]| b.map_or([0.0; 3], f);
                out.push(Pin {
                    node,
                    pos: v(|b| [b.pos.x, b.pos.y, b.pos.z]),
                    rot: v(|b| [b.rot.x, b.rot.y, b.rot.z]),
                });
            }
            _ => {}
        }
    }
    out
}
