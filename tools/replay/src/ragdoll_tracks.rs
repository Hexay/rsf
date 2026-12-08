//! A temp ragdoll's (`player_temp_ragdoll`, `BasePlayer.Ragdoll`) pins on its `vehicle_tracks`
//! track: the joint states its server-simulated `Ragdoll` sent, and when it ended
//! (rsf_server::vehicle::ragdoll).

use std::collections::HashMap;

use capdiff::names::Names;
use rsf_net::{Direction, Packet};
use rsf_proto::generated::protobuf::Ragdoll;
use rsf_proto::{Limits, Message};
use serde::Serialize;

use crate::plan::{Life, Plan};
use crate::vehicle_tracks::Track;

pub const PREFAB: &str = "assets/prefabs/player/player_temp_ragdoll.prefab";

/// `Ragdoll.SetRagdollMessageVals`' packed joints: an `RPCSyncJoints` (`rpc`) or a snapshot's.
#[derive(Debug, Clone, Serialize)]
pub struct Joints {
    pub t: f64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rpc: bool,
    pub positions: Vec<i32>,
    pub rotations: Vec<i32>,
}

/// Fills each ragdoll track's `joints` and `ends` (its last `EntityDestroy`: `StopRagdolling`'s kill).
pub fn fill(plan: &Plan, life: &Life, names: &Names, tracks: &mut [Track]) {
    let index: HashMap<u64, usize> =
        tracks.iter().enumerate().filter(|(_, t)| names.get(t.prefab) == PREFAB).map(|(i, t)| (t.uid, i)).collect();
    if index.is_empty() {
        return;
    }
    let fl = life.finish_loading;
    let server = plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient && p.t >= fl && p.t < life.end);
    for p in server {
        let t = p.t - fl;
        match p.packet() {
            Some(Packet::Entities(e)) => {
                let (Some(n), Some(r)) = (&e.entity.base_networkable, e.entity.ragdoll.as_deref()) else { continue };
                if let Some(&i) = index.get(&n.uid.0) {
                    let tr = &mut tracks[i];
                    if let (None, Some(b)) = (tr.spawn_rot, e.entity.base_entity.as_deref()) {
                        tr.spawn_rot = Some([b.rot.x, b.rot.y, b.rot.z]);
                    }
                    push(&mut tr.joints, t, false, r);
                }
            }
            Some(Packet::RpcMessage(r)) if index.contains_key(&r.entity) && names.get(r.name_id) == "rpcsyncjoints" => {
                if let Ok(m) = Ragdoll::decode(&r.args, Limits::NONE) {
                    push(&mut tracks[index[&r.entity]].joints, t, true, &m);
                }
            }
            Some(Packet::EntityDestroy(d)) => {
                if let Some(&i) = index.get(&d.id) {
                    tracks[i].ends = Some(t);
                }
            }
            _ => {}
        }
    }
}

/// A snapshot repeating the last state to another viewer adds nothing.
fn push(out: &mut Vec<Joints>, t: f64, rpc: bool, r: &Ragdoll) {
    if !rpc && out.last().is_some_and(|j| j.positions == r.positions && j.rotations == r.rotations) {
        return;
    }
    out.push(Joints { t, rpc, positions: r.positions.clone(), rotations: r.rotations.clone() });
}
