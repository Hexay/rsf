//! What a window's save cannot carry, for `rsf.pins` (rsf_server::gather::stream_pins): the
//! despawn timers of saved entities (armed before the save, not in it) that ran out in the
//! window, and the users vanilla's `UserPersistence` had a life story of.

use std::collections::{BTreeMap, HashMap, HashSet};

use capdiff::names::Names;
use rsf_net::{Direction, Packet};
use rsf_proto::generated::protobuf::RespawnInformation;
use rsf_proto::{Limits, Message};
use serde::Serialize;

use crate::events::short;
use crate::group::Group;
use crate::plan::{Life, Plan};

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

#[derive(Debug, Serialize, PartialEq)]
pub struct SavedDespawn {
    pub uid: u64,
    /// Seconds on the pins' clock (after `life.finish_loading`).
    pub at: f64,
}

/// Each saved timed entity vanilla destroyed inside `life` that no client RPC had targeted
/// (a pickup, a loot), at its first destroy.
pub fn saved_despawns(plan: &Plan, life: &Life, saved: &HashSet<u64>, names: &Names) -> Vec<SavedDespawn> {
    let mut prefab: HashMap<u64, String> = HashMap::new();
    let mut touched = HashSet::new();
    let mut out: Vec<SavedDespawn> = Vec::new();
    for p in plan.session.packets.iter().take_while(|p| p.t < life.end) {
        match (&p.packet, p.dir) {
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
                    && prefab.get(&d.id).is_some_and(|p| TIMED.contains(&p.as_str()))
                    && !out.iter().any(|s| s.uid == d.id) =>
            {
                out.push(SavedDespawn { uid: d.id, at: p.t - life.finish_loading });
            }
            _ => {}
        }
    }
    out
}

/// The members that rejoined into a player that had died (`Life::dead`): vanilla's persistence
/// had their last life story, so a new player of theirs waits dead.
pub fn previous_lives(g: &Group) -> Vec<u64> {
    g.members.iter().filter(|m| m.life.dead).map(|m| m.plan.session.userid).collect()
}

/// Per userid of `previous_lives`, that life story as vanilla's death screen showed it: the
/// first `OnRespawnInformation`'s `previousLife`, its proto bytes in hex.
pub fn previous_life_stories(g: &Group, names: &Names) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for m in g.members.iter().filter(|m| m.life.dead) {
        let story = m.plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient).find_map(|p| match &p.packet {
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
