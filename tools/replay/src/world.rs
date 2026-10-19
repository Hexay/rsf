//! Vanilla's runtime world in a life, for the server's `rsf.pins` (rsf_server::gather::pins):
//! entities its spawn populations placed that the .sav lacks, and saved ones gone by the life.

use std::collections::{HashMap, HashSet};

use capdiff::names::Names;
use rsf_net::{Direction, Packet};
use serde::Serialize;

use crate::plan::{Life, Plan};

#[cfg(test)]
#[path = "world_tests.rs"]
mod tests;

#[derive(Debug, Clone, Serialize)]
pub struct WorldPin {
    pub uid: u64,
    pub prefab: u32,
    pub path: String,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    /// Seconds after the life's FinishLoading vanilla spawned it; absent: it exists at boot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<f64>,
}

#[derive(Debug, Default, Serialize)]
pub struct World {
    pub world: Vec<WorldPin>,
    /// Saved uids vanilla destroyed before the life began.
    pub gone: Vec<u64>,
}

/// How long after a GroupEnter vanilla's snapshots of the group's entities keep arriving.
const GROUP_SNAPSHOT: f64 = 2.0;

struct Seen {
    pin: WorldPin,
    /// Vanilla's net ids only grow: a uid above every one seen before was just allocated.
    fresh_at: Option<f64>,
    destroyed_at: Option<f64>,
}

/// Root non-player entities of vanilla's stream up to the life's end: the unsaved ones alive at
/// its start or spawned during it, and the saved ones destroyed before it.
pub fn runtime_world(plan: &Plan, life: &Life, saved: &HashSet<u64>, names: &Names) -> World {
    let mut seen: HashMap<u64, Seen> = HashMap::new();
    let mut destroyed: HashMap<u64, f64> = HashMap::new();
    let mut max_uid = 0;
    let mut entered = f64::NEG_INFINITY;
    for p in plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        if p.t >= life.end {
            break;
        }
        match &p.packet {
            Some(Packet::GroupEnter(_)) => entered = p.t,
            Some(Packet::Entities(e)) => {
                let Some(n) = &e.entity.base_networkable else { continue };
                let uid = n.uid.0;
                let fresh = uid > max_uid && max_uid != 0 && p.t - entered > GROUP_SNAPSHOT;
                max_uid = max_uid.max(uid);
                destroyed.remove(&uid);
                if let Some(s) = seen.get_mut(&uid) {
                    s.destroyed_at = None;
                    continue;
                }
                if saved.contains(&uid) || e.entity.base_player.is_some() || e.entity.parent.as_ref().is_some_and(|p| p.uid.0 != 0) {
                    continue;
                }
                let b = e.entity.base_entity.as_deref();
                let v = |f: fn(&rsf_proto::generated::protobuf::BaseEntity) -> [f32; 3]| b.map_or([0.0; 3], f);
                let pin = WorldPin {
                    uid,
                    prefab: n.prefab_id,
                    path: names.get(n.prefab_id),
                    pos: v(|b| [b.pos.x, b.pos.y, b.pos.z]),
                    rot: v(|b| [b.rot.x, b.rot.y, b.rot.z]),
                    at: None,
                };
                seen.insert(uid, Seen { pin, fresh_at: fresh.then_some(p.t), destroyed_at: None });
            }
            Some(Packet::EntityDestroy(d)) => {
                if let Some(s) = seen.get_mut(&d.id) {
                    s.destroyed_at = Some(p.t);
                } else if saved.contains(&d.id) {
                    destroyed.insert(d.id, p.t);
                }
            }
            _ => {}
        }
    }
    let start = life.finish_loading;
    let mut world: Vec<WorldPin> = seen
        .into_values()
        .filter(|s| s.destroyed_at.is_none_or(|t| t >= start))
        .map(|mut s| {
            s.pin.at = s.fresh_at.filter(|&t| t > start).map(|t| t - start);
            s.pin
        })
        .collect();
    world.sort_by_key(|w| w.uid);
    let mut gone: Vec<u64> = destroyed.into_iter().filter(|&(_, t)| t < start).map(|(u, _)| u).collect();
    gone.sort_unstable();
    World { world, gone }
}
