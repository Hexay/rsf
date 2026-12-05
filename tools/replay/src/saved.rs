//! What a window's save cannot carry, for `rsf.pins` (rsf_server::gather::stream_pins): the
//! despawn timers of saved entities (armed before the save, not in it) that ran out in the
//! window, the placement windows that closed in it, and the users vanilla's `UserPersistence`
//! had a life story of.

use std::collections::{BTreeMap, HashMap, HashSet};

use capdiff::names::Names;
use rsf_net::{Direction, Packet};
use rsf_proto::generated::protobuf::RespawnInformation;
use rsf_proto::{Limits, Message};
use serde::Serialize;

use crate::events::short;
use crate::group::Group;
use crate::plan::{Life, Plan};
use crate::probes::Rec;

#[cfg(test)]
#[path = "saved_tests.rs"]
mod tests;

/// Prefabs whose only destroy without a client action is their despawn timer: `DroppedItem`'s
/// `IdleDestroy`, `BaseCorpse`'s `RemoveCorpse`, `DroppedItemContainer`'s `RemoveMe`,
/// `HackableLockedCrate`'s `DelayedDestroy`.
const TIMED: &[&str] = &[
    "generic_world",
    "player_corpse",
    "item_drop_backpack",
    "item_drop",
    "codelockedhackablecrate",
    "codelockedhackablecrate_oilrig",
    "codelockedhackablecrate_ghostship",
];

/// A `TIMED` prefab or an animal's `BaseCorpse` (`chicken.corpse`, `bear.corpse`, …).
fn timed(prefab: &str) -> bool {
    TIMED.contains(&prefab) || prefab.ends_with(".corpse")
}

#[derive(Debug, Serialize, PartialEq)]
pub struct SavedDespawn {
    pub uid: u64,
    /// Seconds on the pins' clock (after `life.finish_loading`).
    pub at: f64,
}

/// The despawn timers' own methods, as vanilla's probes name them.
const TIMER_FNS: &[&str] = &["DroppedItem.IdleDestroy", "BaseCorpse.RemoveCorpse", "DroppedItemContainer.RemoveMe", "HackableLockedCrate.DelayedDestroy"];

/// Each saved entity's despawn timer that vanilla's probes saw run at or after `origin` (the
/// pins' clock origin, the probes' clock), on the pins' clock: one no client was subscribed to
/// sends no destroy, yet left its group's member count (vehicles2-ramleave's dropped phone).
pub fn probed_despawns(recs: &[Rec], origin: f64, saved: &HashSet<u64>) -> Vec<SavedDespawn> {
    let mut out: Vec<SavedDespawn> = Vec::new();
    for r in recs.iter().filter(|r| r.t >= origin && TIMER_FNS.contains(&r.f.as_str())) {
        if let Some(uid) = r.ent.filter(|u| saved.contains(u) && !out.iter().any(|s| s.uid == *u)) {
            out.push(SavedDespawn { uid, at: r.t - origin });
        }
    }
    out
}

/// `despawns` ([`saved_despawns`]) plus the `probed` ones inside `life` they lack.
pub fn with_probed(mut despawns: Vec<SavedDespawn>, probed: &[SavedDespawn], life: &Life) -> Vec<SavedDespawn> {
    let window = life.end - life.finish_loading;
    for p in probed.iter().filter(|p| p.at < window) {
        if !despawns.iter().any(|s| s.uid == p.uid) {
            despawns.push(SavedDespawn { uid: p.uid, at: p.at });
        }
    }
    despawns
}

/// Each saved timed entity vanilla destroyed inside `life` that no client RPC had targeted
/// (a pickup, a loot), at its first destroy.
pub fn saved_despawns(plan: &Plan, life: &Life, saved: &HashSet<u64>, names: &Names) -> Vec<SavedDespawn> {
    let mut prefab: HashMap<u64, String> = HashMap::new();
    let mut touched = HashSet::new();
    let mut out: Vec<SavedDespawn> = Vec::new();
    for p in plan.session.packets.iter().take_while(|p| p.t < life.end) {
        match (p.packet(), p.dir) {
            (Some(Packet::Entities(e)), Direction::ServerToClient) => {
                if let Some(n) = &e.entity.base_networkable {
                    prefab.entry(n.uid.0).or_insert_with(|| short(&names.get(n.prefab_id)).to_owned());
                }
            }
            (Some(Packet::RpcMessage(r)), Direction::ClientToServer) => {
                touched.insert(r.entity);
            }
            (Some(Packet::EntityDestroy(d)), Direction::ServerToClient)
                if p.t >= life.finish_loading
                    && saved.contains(&d.id)
                    && !touched.contains(&d.id)
                    && prefab.get(&d.id).is_some_and(|p| timed(p))
                    && !out.iter().any(|s| s.uid == d.id) =>
            {
                out.push(SavedDespawn { uid: d.id, at: p.t - life.finish_loading });
            }
            _ => {}
        }
    }
    out
}

/// `DecayEntity.DemolishFlag` (Reserved2) and `BuildingBlock` `CanRotate` (Reserved1): windows
/// opened by placement, closed by an unsaved `Invoke`.
const PLACEMENT_WINDOW_FLAGS: [i32; 2] = [0x100, 0x80];

#[derive(Debug, Serialize, PartialEq)]
pub struct WindowClose {
    pub uid: u64,
    pub flag: i32,
    /// Seconds on the pins' clock (after `life.finish_loading`).
    pub at: f64,
}

/// Saved entities seen with a placement window flag and then without it inside `life`, at that
/// first snapshot without it: the running server's `StopBeingDemolishable`/`StopBeingRotatable`.
pub fn window_closes(plan: &Plan, life: &Life, saved: &HashSet<u64>) -> Vec<WindowClose> {
    let mut last: HashMap<u64, i32> = HashMap::new();
    let mut out: Vec<WindowClose> = Vec::new();
    for p in plan.session.packets.iter().take_while(|p| p.t < life.end) {
        let (Some(Packet::Entities(e)), Direction::ServerToClient) = (p.packet(), p.dir) else {
            continue;
        };
        let (Some(n), Some(b)) = (&e.entity.base_networkable, e.entity.base_entity.as_deref()) else {
            continue;
        };
        if !saved.contains(&n.uid.0) {
            continue;
        }
        if let Some(prev) = last.insert(n.uid.0, b.flags) {
            for flag in PLACEMENT_WINDOW_FLAGS {
                let closed = prev & flag != 0 && b.flags & flag == 0;
                if closed && p.t >= life.finish_loading && !out.iter().any(|c| c.uid == n.uid.0 && c.flag == flag) {
                    out.push(WindowClose { uid: n.uid.0, flag, at: p.t - life.finish_loading });
                }
            }
        }
    }
    out
}

/// Each user's first member in the window, when it rejoined into a player that had died
/// (`Life::dead`): vanilla's persistence had its last life story from before the window, so a new
/// player of theirs waits dead. A later dead rejoin follows a death inside the window, which our
/// server records itself; pinning it would keep the user's fresh first join dead (hunt-14 s3).
fn first_dead_members(g: &Group) -> impl Iterator<Item = &crate::group::Member> {
    let mut seen = HashSet::new();
    g.members
        .iter()
        .filter(move |m| seen.insert(m.plan.session.userid))
        .filter(|m| m.life.dead)
}

pub fn previous_lives(g: &Group) -> Vec<u64> {
    first_dead_members(g).map(|m| m.plan.session.userid).collect()
}

/// Per userid of `previous_lives`, that life story as vanilla's death screen showed it: the
/// first `OnRespawnInformation`'s `previousLife`, its proto bytes in hex.
pub fn previous_life_stories(g: &Group, names: &Names) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for m in first_dead_members(g) {
        let story = m.plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient).find_map(|p| match p.packet(){
            Some(Packet::RpcMessage(r)) if names.get(r.name_id) == "onrespawninformation" => {
                RespawnInformation::decode(&r.args, Limits::NONE).ok()?.previous_life?.to_bytes().ok()
            }
            _ => None,
        });
        if let Some(b) = story {
            let hex = b.iter().map(|x| format!("{x:02x}")).collect();
            out.entry(m.plan.session.userid.to_string()).or_insert(hex);
        }
    }
    out
}
