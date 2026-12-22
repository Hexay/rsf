//! rsf.pins `vehicle_tracks` (rsf_server::vehicle::track): each vehicle's poses as vanilla's
//! rigidbody moved it — settling after a spawn, pushed, rammed — which the server replays.

use std::collections::{HashMap, HashSet};

use capdiff::names::Names;
use capdiff::session::Session;
use capdiff::{PHYS_IMPACT, signal_args};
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
    /// Each `UpdateClients` RPC vanilla sent: its `InvokeRandomized` jitter is the global `Random`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub updates: Vec<f64>,
    /// A Ballista's riderless gun `ServerTick`s that turned it: `(time, dt f32 bits)`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gun_ticks: Vec<(f64, u32)>,
    /// Its `PhysicsEffects` `PhysImpact` signals: `(time, argument)`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub impacts: Vec<(f64, String)>,
    /// Its `Reserved7` (`DetermineIfStationary`: the body asleep, nobody mounted) at each snapshot
    /// that changed it, or that repeated every flag to one viewer (`repeats`: a flip and back
    /// between two sends): `(time, on)`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stationary: Vec<(f64, bool)>,
    /// A temp ragdoll's (`ragdoll_tracks`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub joints: Vec<crate::ragdoll_tracks::Joints>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ends: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spawn_rot: Option<[f32; 3]>,
}

/// A not yet tracked entity's [`Track::updates`] and [`Track::impacts`]: vanilla's invoke runs
/// from ServerInit and a conn can hear it before its snapshot arrives (clocks3-loot-w7's ram at
/// 0.36 s, snapshot at 0.46 s). Only heard sends: an unheard one is no wire byte, and ours' group
/// subscription a frame apart from vanilla's turned one into an extra (vehicles2-ramleave). Saved
/// entities only: a fresh spawn's track starts at its first sighting, after these
/// (turret-flap-s12's ram, 58.47-59.08 s before 59.15 s).
type Early = (Vec<f64>, Vec<(f64, String)>);

/// `BaseEntity.Flags.Reserved7`.
const RESERVED7: i32 = 0x8000;

/// A vehicle whose `Reserved7` is `DetermineIfStationary` alone: a Ballista's is ours
/// (`ballista::owner`), a battering ram's is also its damage stage.
fn pins_stationary(path: &str) -> bool {
    is_vehicle(path) && !path.contains("ballista") && !path.contains("batteringram")
}

/// Per-viewer facts about the merged capture's snapshots, keyed `(uid, unix µs)`.
#[derive(Default)]
pub struct Viewers {
    /// Each snapshot that repeated an entity's flags to the same viewer, with no `GroupEnter`,
    /// `GroupLeave` or `EntityDestroy` between (a (re)subscribe resends unchanged; a respawn enters
    /// every group again without leaving).
    pub repeats: HashSet<(u64, i64)>,
    /// Each single-viewer snapshot's viewer (its connection; `send_rounds`).
    pub conn: HashMap<(u64, i64), u64>,
}

/// [`Viewers`] of every member session.
pub fn viewers<'a>(sessions: impl Iterator<Item = &'a Session>) -> Viewers {
    let mut out = Viewers::default();
    for s in sessions {
        let mut last: HashMap<u64, (u32, i32)> = HashMap::new();
        for p in s.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
            match p.packet(){
                Some(Packet::Entities(e)) => {
                    let (Some(n), Some(b)) = (&e.entity.base_networkable, e.entity.base_entity.as_deref()) else { continue };
                    let key = (n.uid.0, micros(s.start + p.t));
                    if !p.shared {
                        out.conn.insert(key, s.conn);
                    }
                    if last.insert(n.uid.0, (n.group, b.flags)).is_some_and(|(_, f)| f == b.flags) {
                        out.repeats.insert(key);
                    }
                }
                Some(Packet::GroupLeave(g)) => last.retain(|_, v| v.0 != g.0),
                Some(Packet::GroupEnter(g)) => last.retain(|_, v| v.0 != g.0),
                Some(Packet::EntityDestroy(d)) => {
                    last.remove(&d.id);
                }
                _ => {}
            }
        }
    }
    out
}

/// A repeat is a flap only this soon after a real flip (drive repro r7: 0.12, 0.25 s); a body
/// that never flips repeats on other fields' sends (vehicles4's magnet crane, every 0.125 s).
const FLAP_WINDOW: f64 = 0.3;

/// The time of the last pin that changed the flag.
fn last_flip(pins: &[(f64, bool)]) -> Option<f64> {
    pins.windows(2).rev().find(|w| w[0].1 != w[1].1).map(|w| w[1].0)
}

fn micros(unix: f64) -> i64 {
    (unix * 1e6).round() as i64
}

/// The `UpdateClients` RPCs (rsf_server::vehicle::update).
const UPDATE_RPCS: [&str; 9] = [
    "client_batteringramupdate",
    "client_horseupdate",
    "bikeupdate",
    "bikeupdatesc",
    "bikeupdatesp",
    "snowmobileupdate",
    "submarineupdate",
    "modularcarupdate",
    "cl_updatecosmetics",
];

/// Not the cargo ship: the server moves it itself (`events::cargo::movement`, no physics).
fn is_vehicle(path: &str) -> bool {
    path.starts_with("assets/content/vehicles/") && !["subents/", "/ammo/", "/cargoship/"].iter().any(|k| path.contains(k))
}

/// Root entities whose moves other pins or the server already produce: players, AI (animals,
/// NPCs), dropped items (`impacts`), thrown and fired things (`bodies`, `fireballs`), corpses,
/// a deployed elevator's lift (ours' tween).
fn moved_elsewhere(path: &str) -> bool {
    ["assets/prefabs/player/", "assets/rust.ai/", "assets/prefabs/npc/", "assets/prefabs/weapons/", "assets/prefabs/ammo/", "assets/bundled/prefabs/fx/"]
        .iter()
        .any(|p| path.starts_with(p))
        || path == "assets/prefabs/deployable/elevator/elevator_lift.prefab"
        || ["generic_world", "item_drop", "fireball", "corpse", "/fx/", "rocket", "grenade", "explosive"].iter().any(|k| path.contains(k))
}

/// A rigid body vanilla's physics moves: a vehicle, or any other root entity that moved after
/// its first sighting and is none of [`moved_elsewhere`]'s (hackable crates settling, pushed
/// deployables).
fn is_tracked(path: &str) -> bool {
    is_vehicle(path) || path == crate::ragdoll_tracks::PREFAB || (!path.starts_with("assets/content/vehicles/") && !moved_elsewhere(path))
}

fn pose(b: &rsf_proto::generated::protobuf::BaseEntity) -> ([f32; 3], [f32; 3]) {
    ([b.pos.x, b.pos.y, b.pos.z], [b.rot.x, b.rot.y, b.rot.z])
}

/// Every root rigid body seen in the life that moved after its first sighting: a fresh spawn (a
/// uid above every one seen before or an `entity.spawn` reply's, not in `saved`) with its spawn
/// time, else found by uid. `gun_ticks`: `aim_ticks::unridden`, attached to the gun's parent's track.
pub fn tracks(
    plan: &Plan,
    life: &Life,
    names: &Names,
    (saved, spawned): (&HashSet<u64>, &HashSet<u64>),
    gun_ticks: &[(u64, f64, u32)],
    viewers: &Viewers,
) -> Vec<Track> {
    let mut rounds = crate::send_rounds::Rounds::default();
    let mut max_uid = 0;
    let mut parented: HashSet<u64> = HashSet::new();
    let mut parent_of: HashMap<u64, u64> = HashMap::new();
    let mut index: HashMap<u64, usize> = HashMap::new();
    let mut out: Vec<Track> = Vec::new();
    // A saved entity's heard sends before its first snapshot (clocks3-loot-w7's ram); see `Early`.
    let mut early: HashMap<u64, Early> = HashMap::new();
    let fl = life.finish_loading;
    let server = plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient && p.t < life.end);
    for p in server {
        let step = match p.packet(){
            Some(Packet::Entities(e)) => {
                let (Some(n), Some(b)) = (&e.entity.base_networkable, e.entity.base_entity.as_deref()) else { continue };
                let uid = n.uid.0;
                if let Some(p) = e.entity.parent.as_deref().filter(|p| p.uid.0 != 0) {
                    parent_of.insert(uid, p.uid.0);
                }
                // A spawn can be first seen after a higher uid (hunt-12 s21's scrap heli).
                let fresh = uid > max_uid || spawned.contains(&uid);
                max_uid = max_uid.max(uid);
                let (pos, rot) = pose(b);
                let still = b.flags & RESERVED7 != 0;
                let key = (uid, micros(plan.session.start + p.t));
                let repeat = viewers.repeats.contains(&key);
                let copy = viewers.conn.get(&key).is_some_and(|&c| rounds.copy(uid, p.t, c));
                if let Some(&i) = index.get(&uid) {
                    let t = &mut out[i];
                    let repeat = repeat && last_flip(&t.stationary).is_some_and(|f| p.t - fl - f <= FLAP_WINDOW);
                    if pins_stationary(&names.get(t.prefab)) && (repeat || t.stationary.last().is_none_or(|s| s.1 != still)) {
                        t.stationary.push(((p.t - fl).max(0.0), still));
                    }
                }
                if let std::collections::hash_map::Entry::Vacant(slot) = index.entry(uid) {
                    let root = e.entity.parent.as_deref().is_none_or(|p| p.uid.0 == 0);
                    // Neither saved nor fresh: a pinned runtime-world entity (it keeps its uid).
                    if !root || !is_tracked(&names.get(n.prefab_id)) {
                        continue;
                    }
                    let at = (fresh && !saved.contains(&uid) && p.t >= fl).then_some(p.t - fl);
                    slot.insert(out.len());
                    let stationary = if pins_stationary(&names.get(n.prefab_id)) { vec![((p.t - fl).max(0.0), still)] } else { Vec::new() };
                    let (updates, impacts) = early.remove(&uid).filter(|_| at.is_none()).unwrap_or_default();
                    let spawn_rot = at.map(|_| rot);
                    out.push(Track { uid, prefab: n.prefab_id, at, spawn: pos, steps: Vec::new(), updates, gun_ticks: Vec::new(), impacts, stationary, joints: Vec::new(), ends: None, spawn_rot });
                    continue;
                }
                // A child whose spawn snapshot predates its SetParent: its poses are local.
                if e.entity.parent.as_deref().is_some_and(|p| p.uid.0 != 0) {
                    parented.insert(uid);
                    continue;
                }
                if copy {
                    continue;
                }
                (uid, Step { t: p.t - fl, pos, rot, group: Some(n.group) })
            }
            Some(Packet::EntityPosition(e)) if index.contains_key(&e.id) => {
                let (pos, rot) = ([e.position.x, e.position.y, e.position.z], [e.rotation.x, e.rotation.y, e.rotation.z]);
                (e.id, Step { t: p.t - fl, pos, rot, group: None })
            }
            Some(Packet::RpcMessage(r)) if UPDATE_RPCS.iter().any(|n| names.get(r.name_id) == *n) => {
                // Two runs a frame apart are vanilla's invoke catching up after a hitch.
                if p.t >= fl {
                    match index.get(&r.entity) {
                        Some(&i) => out[i].updates.push(p.t - fl),
                        None if !p.unheard => early.entry(r.entity).or_default().0.push(p.t - fl),
                        None => {}
                    }
                }
                continue;
            }
            Some(Packet::RpcMessage(r)) if p.t >= fl && names.get(r.name_id) == "signalfromserverex" => {
                if let Some((PHYS_IMPACT, arg)) = signal_args(&r.args) {
                    let impact = (p.t - fl, arg.to_owned());
                    match index.get(&r.entity) {
                        Some(&i) => out[i].impacts.push(impact),
                        None if !p.unheard => early.entry(r.entity).or_default().1.push(impact),
                        None => {}
                    }
                }
                continue;
            }
            _ => continue,
        };
        // A pose resent unchanged (a viewer streaming it in, a flag update) is no movement.
        let track = &mut out[index[&step.0]];
        if p.t < fl || track.steps.last().map_or(track.spawn, |s| s.pos) == step.1.pos {
            continue;
        }
        if step.1.group.is_some() {
            rounds.stepped(step.0, p.t);
        }
        track.steps.push(step.1);
    }
    for &(gun, t, dt) in gun_ticks {
        if let Some(&i) = parent_of.get(&gun).and_then(|p| index.get(p)) {
            out[i].gun_ticks.push((t, dt));
        }
    }
    crate::ragdoll_tracks::fill(plan, life, names, &mut out);
    let flips = |t: &Track| t.stationary.len() > 1 || t.stationary.iter().any(|s| s.1);
    let pinned = |t: &Track| !t.steps.is_empty() || !t.updates.is_empty() || !t.gun_ticks.is_empty() || !t.impacts.is_empty() || !t.joints.is_empty();
    out.retain(|t| (pinned(t) || flips(t)) && !parented.contains(&t.uid));
    // A check of ours' own UpdateClients clock (the fixed-grid repro, data/repro/drive.txt).
    if std::env::var_os("RSF_REPLAY_UNPIN_UPDATES").is_some() {
        out.iter_mut().for_each(|t| t.updates.clear());
    }
    out
}

/// A pose this close before the end save means the body may still be moving there (vanilla's
/// end saves: 0.22 s → awake, itemact-throw-s31; ≥ 5.4 s → asleep, turret-hostile-s7, sja2, mount-staletick).
const REST_QUIET: f64 = 1.0;

/// Marks each pinned track (`pins["vehicle_tracks"]`) whose last pose lies within `REST_QUIET`
/// of the end save (`save`, pins' clock): ours keeps it awake (rsf_server `claim_stationary`).
pub fn mark_moving_at_save(tracks: &mut serde_json::Value, save: f64) {
    for t in tracks.as_array_mut().into_iter().flatten() {
        let last = t["steps"].as_array().and_then(|s| s.last()).and_then(|s| s["t"].as_f64());
        if last.is_some_and(|l| save - l < REST_QUIET) {
            t["moving_at_save"] = serde_json::json!(true);
        }
    }
}
