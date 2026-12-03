//! rsf.pins `item_tracks` (rsf_server::item_physics::track): each dropped item's, dropped bag's,
//! player and animal corpse's poses as vanilla's rigidbody moved them (tumbling, rolling, re-woken by a
//! pile shifting), which no sphere of ours reproduces.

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
    /// The send's frame `Time.time` (`Pkt::send_time`): the pose was the transform from that
    /// frame's start on; `t` is the write thread's stamp, up to a frame later.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tt: Option<f32>,
}

#[derive(Debug, Serialize)]
pub struct Track {
    pub uid: u64,
    pub prefab: u32,
    /// A fresh spawn's time (seconds after FinishLoading); `None`: in the start save.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<f64>,
    pub spawn: [f32; 3],
    /// A corpse's `corpse.parentID`: the dead entity, whose id ours shares when it was pinned.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<u64>,
    pub steps: Vec<Step>,
}

/// The bodies `rsf_server::item_physics` settles.
fn is_body(path: &str) -> bool {
    path.ends_with("/generic_world.prefab")
        || path.contains("/item_drop")
        || path.ends_with("/player_corpse.prefab")
        || (path.starts_with("assets/rust.ai/agents/") && path.ends_with(".corpse.prefab") && !path.contains("/npcplayer/"))
}

#[derive(Default)]
struct Seen {
    index: usize,
    /// The last `EntityPosition` stamp taken: each replayed client gets its own copy of a tick,
    /// a little apart, so an older one can arrive after a newer one.
    stamp: f32,
}

/// Every root body of [`is_body`]'s seen in the life, with each pose it was sent at after
/// FinishLoading (snapshots and position ticks; a fresh one's first is its spawn).
pub fn item_tracks(plan: &Plan, life: &Life, names: &Names, saved: &HashSet<u64>) -> Vec<Track> {
    let mut max_uid = 0;
    let mut seen: HashMap<u64, Seen> = HashMap::new();
    let mut out: Vec<Track> = Vec::new();
    let fl = life.finish_loading;
    let server = plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient && p.t >= fl);
    for p in server {
        let (uid, pos, rot) = match p.packet(){
            Some(Packet::Entities(e)) => {
                let (Some(n), Some(b)) = (&e.entity.base_networkable, e.entity.base_entity.as_deref()) else { continue };
                let uid = n.uid.0;
                let fresh = uid > max_uid;
                max_uid = max_uid.max(uid);
                if e.entity.parent.as_deref().is_some_and(|p| p.uid.0 != 0) {
                    continue;
                }
                let (pos, rot) = ([b.pos.x, b.pos.y, b.pos.z], [b.rot.x, b.rot.y, b.rot.z]);
                if let std::collections::hash_map::Entry::Vacant(slot) = seen.entry(uid) {
                    if !is_body(&names.get(n.prefab_id)) {
                        continue;
                    }
                    let at = (fresh && !saved.contains(&uid)).then_some(p.t - fl);
                    slot.insert(Seen { index: out.len(), stamp: f32::MIN });
                    let parent = e.entity.corpse.as_deref().map(|c| c.parent_id.0).filter(|&p| p != 0);
                    out.push(Track { uid, prefab: n.prefab_id, at, spawn: pos, parent, steps: Vec::new() });
                }
                (uid, pos, rot)
            }
            Some(Packet::EntityPosition(e)) if e.parent.is_none_or(|p| p == 0) => {
                let Some(s) = seen.get_mut(&e.id).filter(|s| e.time > s.stamp) else { continue };
                s.stamp = e.time;
                (e.id, [e.position.x, e.position.y, e.position.z], [e.rotation.x, e.rotation.y, e.rotation.z])
            }
            _ => continue,
        };
        let track = &mut out[seen[&uid].index];
        // A pose resent unchanged (a viewer streaming it in, a flag update) is no movement.
        if track.steps.last().is_some_and(|s| s.pos == pos && s.rot == rot) {
            continue;
        }
        track.steps.push(Step { t: p.t - fl, pos, rot, tt: p.send_time });
    }
    out
}
