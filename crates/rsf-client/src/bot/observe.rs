//! What the server did after an intent: drained from the client's packet tap and diffed against
//! the state model from before it.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use rsf_net::{NetReader, Packet};
use rsf_proto::generated::protobuf::Entity;
use serde::Serialize;

use super::truth::Truth;
use super::view::View;
use crate::rpc::ids as rpc_ids;

/// Periodic RPCs that say nothing about the intent.
const NOISE: [&str; 2] = ["updatemetabolism", "updaterichpresencestate"];

#[derive(Debug, Clone, Default, Serialize)]
pub struct Outcome {
    /// Server→client RPCs to us, our held items or the target, by name → count.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub rpcs: BTreeMap<String, u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub toasts: Vec<String>,
    /// ConsoleMessage replies and server console commands (note.inv, chat.add, …).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub console: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub spawned: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub destroyed: Vec<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub inventory: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub loot: Option<String>,
    #[serde(skip_serializing_if = "is_zero")]
    pub corrections: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kicked: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// `gametip.showtoast_translated <style> "<token>" "<english>" …` (the style quoted or not):
/// the first quoted argument that is not a number, else the whole line.
fn toast_token(line: &str) -> String {
    line.split('"')
        .skip(1)
        .step_by(2)
        .find(|s| !s.is_empty() && s.parse::<i32>().is_err())
        .unwrap_or(line)
        .to_owned()
}

/// `Client_ShowFormattedErrorToast(string token, string arg)`: the token.
fn toast_text(args: &[u8]) -> String {
    NetReader::new(args).string().unwrap_or_default()
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Outcome {
    /// The coarse class the histogram counts.
    pub fn label(&self) -> &'static str {
        if self.kicked.is_some() {
            "kicked"
        } else if self.error.is_some() {
            "error"
        } else if self.corrections > 0 {
            "corrected"
        } else if !self.toasts.is_empty() {
            "toast"
        } else if self.loot.is_some() {
            "loot"
        } else if !self.spawned.is_empty() || !self.destroyed.is_empty() {
            "world"
        } else if self.inventory {
            "inventory"
        } else if !self.rpcs.is_empty() || !self.console.is_empty() {
            "reply"
        } else {
            "silent"
        }
    }

    pub fn failed(reason: impl Into<String>) -> Self {
        Self {
            error: Some(reason.into()),
            ..Self::default()
        }
    }
}

/// Us, our held entities and the target.
fn mine(v: &View, target: u64) -> BTreeSet<u64> {
    v.near
        .iter()
        .filter(|n| n.parent == v.own_id)
        .map(|n| n.id)
        .chain([v.own_id, target])
        .collect()
}

/// New entities farther than this from us and the target don't answer an intent: the other
/// bots' spawns and the world streaming in after a teleport ran settles to their cap.
const AROUND: f32 = 15.0;

/// Which packets answer an intent: what [`drain`] counts, plus snapshots of entities that were
/// not around before it, near us or the target. The settle wait ends once these go quiet.
pub struct Watch {
    mine: BTreeSet<u64>,
    known: HashSet<u64>,
    close: HashSet<u64>,
    around: Vec<(f32, f32)>,
}

impl Watch {
    pub fn new(before: &View, target: u64) -> Self {
        let at = before.near.iter().find(|n| n.id == target && target != 0).map(|n| (n.pos.x, n.pos.z));
        Self {
            mine: mine(before, target),
            known: before.near.iter().map(|n| n.id).collect(),
            close: before.near.iter().filter(|n| n.dist < 10.0).map(|n| n.id).collect(),
            around: [(before.pos.x, before.pos.z)].into_iter().chain(at).collect(),
        }
    }

    /// A child's position is parent-local: it counts as near.
    fn near(&self, e: &Entity) -> bool {
        e.parent.is_some()
            || e.base_entity.as_deref().is_none_or(|b| self.around.iter().any(|p| (p.0 - b.pos.x).hypot(p.1 - b.pos.z) < AROUND))
    }

    pub fn related(&self, p: &Packet, truth: &Truth) -> bool {
        match p {
            Packet::RpcMessage(m) => {
                self.mine.contains(&m.entity) && !NOISE.contains(&truth.name(m.name_id).as_str())
            }
            Packet::ConsoleMessage(_) => true,
            Packet::ConsoleCommandS2C(c) => !c.0.starts_with("chat.add"),
            Packet::Entities(e) => e
                .entity
                .base_networkable
                .as_deref()
                .is_some_and(|n| self.mine.contains(&n.uid.0) || (!self.known.contains(&n.uid.0) && self.near(&e.entity))),
            Packet::EntityDestroy(m) => self.mine.contains(&m.id) || self.close.contains(&m.id),
            Packet::EntityFlags(m) => self.mine.contains(&m.id),
            Packet::DisconnectReason(_) => true,
            _ => false,
        }
    }
}

/// One intent's server traffic (`packets`, in arrival order) and the state change it made.
pub fn drain(
    packets: Vec<Packet>,
    truth: &Truth,
    before: &View,
    after: &View,
    target: u64,
) -> Outcome {
    let mut o = Outcome::default();
    let mine = mine(after, target);
    for p in packets {
        match p {
            Packet::RpcMessage(m) if mine.contains(&m.entity) => match m.name_id {
                rpc_ids::FORCE_POSITION_TO | rpc_ids::FORCE_POSITION_TO_PARENT_OFFSET => {
                    o.corrections += 1
                }
                id if truth.name(id).contains("toast") => o.toasts.push(toast_text(&m.args)),
                id if NOISE.contains(&truth.name(id).as_str()) => {}
                id => *o.rpcs.entry(truth.name(id)).or_default() += 1,
            },
            Packet::ConsoleMessage(c) => o.console.push(c.0),
            Packet::ConsoleCommandS2C(c) if c.0.starts_with("gametip.showtoast") => {
                o.toasts.push(toast_token(&c.0))
            }
            // Chat is every bot's setup gift broadcast, not a reply to this intent.
            Packet::ConsoleCommandS2C(c) if c.0.starts_with("chat.add") => {}
            Packet::ConsoleCommandS2C(c) => o.console.push(c.0),
            _ => {}
        }
    }
    // Our own held entities come and go with the inventory; that is the `inventory` flag.
    let ids = |v: &View| {
        v.near
            .iter()
            .filter(|n| n.parent != v.own_id)
            .map(|n| (n.id, n.prefab))
            .collect::<BTreeMap<_, _>>()
    };
    let (was, now) = (ids(before), ids(after));
    o.spawned = now
        .iter()
        .filter(|(id, _)| !was.contains_key(id))
        .map(|(_, p)| truth.short(*p))
        .collect();
    o.destroyed = was
        .iter()
        .filter(|(id, _)| !now.contains_key(id) && before.near.iter().any(|n| n.id == **id && n.dist < 10.0))
        .map(|(_, p)| truth.short(*p))
        .collect();
    let inv = |v: &View| v.items.iter().map(|i| (i.uid, i.amount, i.container, i.slot)).collect::<Vec<_>>();
    o.inventory = inv(before) != inv(after);
    o.loot = match (before.loot_entity, after.loot_entity) {
        (0, 0) => None,
        (0, e) => Some(format!("opened {e}")),
        (_, 0) => Some("closed".into()),
        (a, b) if a != b => Some(format!("switched to {b}")),
        _ if before.loot_items != after.loot_items => Some("changed".into()),
        _ => None,
    };
    o
}
