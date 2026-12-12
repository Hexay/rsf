//! The `npcs` section of `rsf.pins` (gather::pins): the recording's player-type NPCs, read off
//! vanilla's stream by tools/replay (`npcs.rs`). Times are on the pins' clock, as `animals`'.

use serde::Deserialize;

use crate::animal::pins::{Regroup, RpcPin, Step};

/// A later snapshot whose state changed (flags, model state, held entity …).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SnapPin {
    pub t: f64,
    /// Hex `ProtoBuf.Entity`.
    pub snapshot: String,
}

/// One NPC (or one of its children: `parent` set) as vanilla networked it: its first snapshot,
/// then its puppet track (`animal::puppet`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct NpcPin {
    pub uid: u64,
    pub prefab: u32,
    /// The NPC a child (held entity) hangs off; 0 for an NPC.
    #[serde(default)]
    pub parent: u64,
    /// Hex `ProtoBuf.Entity`: what it spawns as.
    pub snapshot: String,
    #[serde(default)]
    pub start: Option<Step>,
    #[serde(default)]
    pub track: Vec<Step>,
    #[serde(default)]
    pub leaves: Vec<f64>,
    #[serde(default)]
    pub regroups: Vec<Regroup>,
    #[serde(default)]
    pub rpcs: Vec<RpcPin>,
    #[serde(default)]
    pub snaps: Vec<SnapPin>,
    /// A child's first vanilla send, when later than its parent's: limited till then.
    #[serde(default)]
    pub first: Option<f64>,
    /// That send's frame (`Time.time`).
    #[serde(default)]
    pub first_tt: Option<f32>,
    /// From each time on, whether its group slot is ahead of its parent's (`npc::AheadOfParent`).
    #[serde(default)]
    pub ahead: Vec<(f64, bool)>,
}

/// A grenade an NPC's AI threw (`ThrownWeapon.ServerThrow`): spawned at vanilla's pose with
/// vanilla's uid, flown along vanilla's track, set off at its explosion (`npc::throws`).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ThrowPin {
    pub t: f64,
    pub uid: u64,
    pub prefab: u32,
    pub thrower: u64,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    /// Its first snapshot's network group.
    #[serde(default)]
    pub group: u32,
    #[serde(default)]
    pub track: Vec<Step>,
    #[serde(default)]
    pub boom: Option<f64>,
}
