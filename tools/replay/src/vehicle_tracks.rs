//! rsf.pins `vehicle_tracks` (rsf_server::vehicle::track): each vehicle's poses as vanilla's
//! rigidbody moved it — settling after a spawn, pushed, rammed — which the server replays.

use std::collections::{HashMap, HashSet};

use capdiff::names::Names;
use rsf_net::{Direction, Packet};
use serde::Serialize;

use crate::plan::{Life, Plan};

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Step {
    pub t: f64,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    /// From a snapshot (`SendNetworkUpdate`) and its group; else an `EntityPosition`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<u32>,
}

#[derive(Debug, Serialize)]
pub struct Track {
    pub uid: u64,
    pub prefab: u32,
    /// A fresh spawn's time (seconds after FinishLoading) and pose; `None`: a saved vehicle.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<f64>,
    pub spawn: [f32; 3],
    pub steps: Vec<Step>,
}

fn is_vehicle(path: &str) -> bool {
    path.starts_with("assets/content/vehicles/") && !path.contains("/subents/") && !path.contains("/ammo/")
}

fn pose(b: &rsf_proto::generated::protobuf::BaseEntity) -> ([f32; 3], [f32; 3]) {
    ([b.pos.x, b.pos.y, b.pos.z], [b.rot.x, b.rot.y, b.rot.z])
}

/// Every root vehicle seen in the life — saved (`saved` uids) or a fresh spawn (a uid above every
/// one seen before) — that moved after its first sighting.
pub fn tracks(plan: &Plan, life: &Life, names: &Names, saved: &HashSet<u64>) -> Vec<Track> {
    let mut max_uid = 0;
    let mut index: HashMap<u64, usize> = HashMap::new();
    let mut out: Vec<Track> = Vec::new();
    let fl = life.finish_loading;
    let server = plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient && p.t < life.end);
    for p in server {
        let step = match &p.packet {
            Some(Packet::Entities(e)) => {
                let (Some(n), Some(b)) = (&e.entity.base_networkable, e.entity.base_entity.as_deref()) else { continue };
                let uid = n.uid.0;
                let fresh = uid > max_uid;
                max_uid = max_uid.max(uid);
                let (pos, rot) = pose(b);
                if let std::collections::hash_map::Entry::Vacant(slot) = index.entry(uid) {
                    let root = e.entity.parent.as_deref().is_none_or(|p| p.uid.0 == 0);
                    if !root || !is_vehicle(&names.get(n.prefab_id)) || !(saved.contains(&uid) || fresh) {
                        continue;
                    }
                    let at = (fresh && !saved.contains(&uid) && p.t >= fl).then_some(p.t - fl);
                    slot.insert(out.len());
                    out.push(Track { uid, prefab: n.prefab_id, at, spawn: pos, steps: Vec::new() });
                    continue;
                }
                (uid, Step { t: p.t - fl, pos, rot, group: Some(n.group) })
            }
            Some(Packet::EntityPosition(e)) if index.contains_key(&e.id) => {
                let (pos, rot) = ([e.position.x, e.position.y, e.position.z], [e.rotation.x, e.rotation.y, e.rotation.z]);
                (e.id, Step { t: p.t - fl, pos, rot, group: None })
            }
            _ => continue,
        };
        // A pose resent unchanged (a viewer streaming it in, a flag update) is no movement.
        let track = &mut out[index[&step.0]];
        if p.t < fl || track.steps.last().map_or(track.spawn, |s| s.pos) == step.1.pos {
            continue;
        }
        track.steps.push(step.1);
    }
    out.retain(|t| !t.steps.is_empty());
    out
}
