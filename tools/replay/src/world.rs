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
    /// A junkpile's `SinkAndDestroy` (its randomized `TimeOut`), seconds after FinishLoading.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sink: Option<f64>,
    /// What its spawn groups held then (`SpawnGroup.Clear`): the uids destroyed in that frame.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sink_group: Vec<u64>,
    /// Older than the .sav's newest entity, so alive when it was written, yet not in it:
    /// `enableSaving` was off (a SpawnGroup's spawn).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unsaved: bool,
    /// An unsaved one's first snapshot (hex `ProtoBuf.Entity`): what the server places when no
    /// population of ours spawns its type (deep sea portals, barricades, sharks).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub snapshot: String,
    /// An unsaved one's parented descendants vanilla sent (a dive site's crates and buoy), parents
    /// first, each as its first snapshot (local pose).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<ChildPin>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChildPin {
    pub uid: u64,
    pub prefab: u32,
    pub parent: u64,
    pub snapshot: String,
}

#[derive(Debug, Default, Serialize)]
pub struct World {
    pub world: Vec<WorldPin>,
    /// Saved uids vanilla destroyed before the life began.
    pub gone: Vec<u64>,
    /// Unsaved children of a saved junk pile alive at the life's start (a water pile's barrels:
    /// JunkPileWaterSpawner parents them; a load's `SpawnInitialCoroutine`, which a pinned replay
    /// skips, would roll new ones). proj2-pitchsetter: pile 4949's 22294/22455/22459/22463.
    pub hosted: Vec<ChildPin>,
}

/// A saved parent whose unsaved children are pinned ([`World::hosted`]), by prefab path.
fn hosts(path: &str) -> bool {
    path.contains("/junkpile")
}

/// How long after a GroupEnter vanilla's snapshots of the group's entities keep arriving.
const GROUP_SNAPSHOT: f64 = 2.0;
/// Destroys this close before a `CLIENT_StartSink` are the same server frame's group clear.
const SAME_FRAME: f64 = 0.001;

struct Seen {
    pin: WorldPin,
    /// Vanilla's net ids only grow: a uid above every one seen before was just allocated.
    fresh_at: Option<f64>,
    /// A new uid's first snapshot without its item: an `ItemPickup.Spawn` sends one before
    /// `InitializeItem` (a group snapshot of a standing one has it), so the next with it confirms.
    itemless_at: Option<f64>,
    destroyed_at: Option<f64>,
    first: f64,
}

/// Root non-player entities of vanilla's stream up to the life's end: the unsaved ones alive at
/// its start or spawned during it, and the saved ones destroyed before it.
pub fn runtime_world(plan: &Plan, life: &Life, saved: &HashSet<u64>, names: &Names) -> World {
    runtime_world_since(plan, life, saved, names, None)
}

/// Recorded spawn times (tap `spawn` records, warped to the plan's clock) replace the first-seen
/// guess of each pin's `at`; captures without them keep the guess.
pub fn apply_spawn_times(world: &mut World, spawns: &[capdiff::session::Spawn], plan: &Plan, life: &Life) {
    let at: HashMap<u64, f64> = spawns.iter().filter(|s| !s.load).map(|s| (s.uid, s.t - plan.session.start - life.finish_loading)).collect();
    for w in &mut world.world {
        match at.get(&w.uid) {
            Some(&t) if t > 0.0 => {
                w.at = Some(t);
                w.unsaved = false;
            }
            Some(_) => w.at = None,
            None => {}
        }
    }
}

/// [`runtime_world`] for a window that opened at vanilla's last given uid `uid_base`: a uid past
/// it was allocated in the window, so it is never alive at boot (`at` ≥ 0 from its first sight),
/// even when first seen in a group's burst after a later uid.
pub fn runtime_world_since(plan: &Plan, life: &Life, saved: &HashSet<u64>, names: &Names, uid_base: Option<u64>) -> World {
    let mut seen: HashMap<u64, Seen> = HashMap::new();
    let mut destroyed: HashMap<u64, f64> = HashMap::new();
    let mut max_uid = 0;
    let saved_max = saved.iter().max().copied().unwrap_or(u64::MAX);
    let mut entered = f64::NEG_INFINITY;
    let mut frame_destroys: Vec<(f64, u64)> = Vec::new();
    // child uid → its root pin's uid; each root's children, first-seen order (parents first)
    let mut root_of: HashMap<u64, u64> = HashMap::new();
    let mut children: HashMap<u64, Vec<ChildPin>> = HashMap::new();
    let mut sinks: HashMap<u64, (f64, Vec<u64>)> = HashMap::new();
    let mut saved_hosts: HashSet<u64> = HashSet::new();
    // hosted child uid → (pin, destroyed at)
    let mut hosted: HashMap<u64, (ChildPin, Option<f64>)> = HashMap::new();
    // A replayed client's `entity.spawn` in the life: ours spawns it from the command itself.
    let mut commanded: HashSet<u64> = HashSet::new();
    for p in plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        if p.t >= life.end {
            break;
        }
        match &p.packet {
            Some(Packet::ConsoleMessage(m)) if p.t >= life.finish_loading => {
                commanded.extend(crate::view::spawn_reply(&m.0).map(|(_, id)| id));
            }
            Some(Packet::GroupEnter(_)) => entered = p.t,
            Some(Packet::Entities(e)) => {
                let Some(n) = &e.entity.base_networkable else { continue };
                let uid = n.uid.0;
                let new_uid = uid > max_uid && max_uid != 0;
                // Above every saved uid: spawned after the save, even if first seen in a group's burst.
                let in_window = uid_base.is_some_and(|b| uid > b);
                let fresh = in_window || new_uid && (p.t - entered > GROUP_SNAPSHOT || uid > saved_max);
                max_uid = max_uid.max(uid);
                destroyed.remove(&uid);
                if let Some(s) = seen.get_mut(&uid) {
                    s.destroyed_at = None;
                    if e.entity.world_item.is_some() && s.fresh_at.is_none() {
                        s.fresh_at = s.itemless_at.take();
                    }
                    continue;
                }
                if saved.contains(&uid) && hosts(&names.get(n.prefab_id)) {
                    saved_hosts.insert(uid);
                }
                if saved.contains(&uid) || e.entity.base_player.is_some() {
                    continue;
                }
                let parent = e.entity.parent.as_ref().map_or(0, |p| p.uid.0);
                if let Some(h) = hosted.get_mut(&uid) {
                    h.1 = None;
                    continue;
                }
                if saved_hosts.contains(&parent) && !fresh && uid < saved_max {
                    hosted.insert(uid, (ChildPin { uid, prefab: n.prefab_id, parent, snapshot: hex(&e.entity) }, None));
                    continue;
                }
                if parent != 0 {
                    let root = if seen.contains_key(&parent) { Some(parent) } else { root_of.get(&parent).copied() };
                    if let Some(root) = root.filter(|_| !root_of.contains_key(&uid)) {
                        root_of.insert(uid, root);
                        children.entry(root).or_default().push(ChildPin { uid, prefab: n.prefab_id, parent, snapshot: hex(&e.entity) });
                    }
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
                    sink: None,
                    sink_group: Vec::new(),
                    unsaved: false,
                    snapshot: hex(&e.entity),
                    children: Vec::new(),
                };
                let itemless_at = (new_uid && e.entity.world_item.is_none()).then_some(p.t);
                seen.insert(uid, Seen { pin, fresh_at: fresh.then_some(p.t), itemless_at, destroyed_at: None, first: p.t });
            }
            Some(Packet::RpcMessage(r)) if names.get(r.name_id) == "client_startsink" && seen.contains_key(&r.entity) => {
                let group = frame_destroys.iter().filter(|&&(t, _)| p.t - t < SAME_FRAME).map(|&(_, u)| u);
                let mut group: Vec<u64> = group.collect();
                group.sort_unstable();
                group.dedup();
                sinks.entry(r.entity).or_insert((p.t, group));
            }
            Some(Packet::EntityDestroy(d)) => {
                frame_destroys.retain(|&(t, _)| p.t - t < SAME_FRAME);
                frame_destroys.push((p.t, d.id));
                if let Some(s) = seen.get_mut(&d.id) {
                    s.destroyed_at = Some(p.t);
                } else if let Some(h) = hosted.get_mut(&d.id) {
                    h.1 = Some(p.t);
                } else if saved.contains(&d.id) {
                    destroyed.insert(d.id, p.t);
                }
            }
            _ => {}
        }
    }
    let start = life.finish_loading;
    let newest_saved = saved.iter().max().copied().unwrap_or(0);
    let mut in_life: Vec<(u64, f64)> =
        seen.iter().filter_map(|(&u, s)| s.fresh_at.filter(|&t| t > start).map(|t| (u, t))).collect();
    in_life.sort_by_key(|w| w.0);
    let mut world: Vec<WorldPin> = seen
        .into_values()
        .filter(|s| s.destroyed_at.is_none_or(|t| t >= start) && !commanded.contains(&s.pin.uid))
        .map(|mut s| {
            if s.fresh_at.is_none() {
                s.fresh_at = bracketed(&in_life, s.pin.uid, s.first);
            }
            s.pin.at = if uid_base.is_some_and(|b| s.pin.uid > b) {
                s.fresh_at.map(|t| (t - start).max(0.0))
            } else {
                s.fresh_at.filter(|&t| t > start).map(|t| t - start)
            };
            s.pin.unsaved = s.pin.at.is_none() && s.pin.uid < newest_saved;
            if s.pin.unsaved {
                s.pin.children = children.remove(&s.pin.uid).unwrap_or_default();
            } else {
                s.pin.snapshot.clear();
            }
            if let Some((t, group)) = sinks.remove(&s.pin.uid).filter(|&(t, _)| t >= start) {
                s.pin.sink = Some(t - start);
                s.pin.sink_group = group;
            }
            s.pin
        })
        .collect();
    world.sort_by_key(|w| w.uid);
    let mut gone: Vec<u64> = destroyed.into_iter().filter(|&(_, t)| t < start).map(|(u, _)| u).collect();
    gone.sort_unstable();
    let mut hosted: Vec<ChildPin> = hosted.into_values().filter(|h| h.1.is_none_or(|t| t >= start)).map(|h| h.0).collect();
    hosted.sort_by_key(|c| c.uid);
    World { world, gone, hosted }
}

/// A uid between two allocated in the life was allocated between them (net ids only grow): first
/// seen a group's burst after the higher one (B198 junkpile 25081: between 25004 and 25092,
/// pinned at 61.7 s, first sent at 100 s), it spawned no later than that one's first sight.
/// Seen in the same burst, its own sight already times it (combat-bites-s4's join-burst barrels:
/// timing them by neighbours moved ours' uids, probes≠ +68).
fn bracketed(in_life: &[(u64, f64)], uid: u64, first: f64) -> Option<f64> {
    let i = in_life.partition_point(|w| w.0 < uid);
    let (lo, hi) = (in_life.get(i.checked_sub(1)?)?, in_life.get(i)?);
    (first - hi.1 > GROUP_SNAPSHOT).then_some(lo.1.min(hi.1))
}

fn hex(e: &rsf_proto::generated::protobuf::Entity) -> String {
    use rsf_proto::Message;
    e.to_bytes().unwrap_or_default().iter().map(|b| format!("{b:02x}")).collect()
}
