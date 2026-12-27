//! One recorded clock tick (`rsf.pins` `clock_ticks`, see [`super::pins`]).
//!
//! Hundreds of thousands per window, nearly all `spoil` / `needs` records that carry only
//! `tt`/`dt`/`flags`: those stay inline, the rest of [`TickData`] is boxed only when a record
//! sets any of it. Reads go through `Deref`, so `tick.aim0` reads as before.

use std::ops::Deref;
use std::sync::LazyLock;

use serde::Deserialize;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(from = "TickData")]
pub struct Tick {
    pub tt: Option<u32>,
    pub dt: Option<u32>,
    pub flags: Option<u8>,
    extra: Option<Box<TickData>>,
}

static NONE: LazyLock<TickData> = LazyLock::new(TickData::default);

impl Deref for Tick {
    type Target = TickData;

    fn deref(&self) -> &TickData {
        self.extra.as_deref().unwrap_or(&NONE)
    }
}

impl From<TickData> for Tick {
    fn from(d: TickData) -> Self {
        let (tt, dt, flags) = (d.tt, d.dt, d.flags);
        let common = d == TickData { tt, dt, flags, ..Default::default() };
        Tick { tt, dt, flags, extra: (!common).then(|| Box::new(d)) }
    }
}

impl Tick {
    pub fn dt(&self) -> Option<f32> {
        self.dt.map(f32::from_bits)
    }

    pub fn rt(&self) -> Option<f32> {
        self.rt.map(f32::from_bits)
    }

    pub fn has(&self, flag: u8) -> bool {
        self.flags.unwrap_or(0) & flag != 0
    }
}

/// Every field a tick record can carry, as the JSON has it.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
pub struct TickData {
    /// Vanilla's `Time.time`, f32 bits (`Now`).
    #[serde(default)]
    pub tt: Option<u32>,
    /// f32 bits; a turret record without one is a `SendAimDir` run.
    #[serde(default)]
    pub dt: Option<u32>,
    /// needs: 1 sleeping scale, 2 grazing, 4 from a trough, 8 drinking.
    #[serde(default)]
    pub flags: Option<u8>,
    /// turret: the Random state before a retarget's draws.
    #[serde(default)]
    pub s0: Option<[u32; 4]>,
    /// turret: `aimDir` / `targetAimDir` before the tick, `transform.forward`, the retarget's
    /// result (f32 bits).
    #[serde(default)]
    pub aim0: Option<[u32; 3]>,
    #[serde(default)]
    pub target0: Option<[u32; 3]>,
    #[serde(default)]
    pub fwd: Option<[u32; 3]>,
    #[serde(default)]
    pub target: Option<[u32; 3]>,
    /// gen2_state: `State_Roam.spawnPosition` once set (the roam's home).
    #[serde(default)]
    pub home: Option<[u32; 3]>,
    /// gen2_state rewritten at a mark: the senses' `nextRefreshTime`, `LastTickTime` (f64 bits).
    #[serde(default)]
    pub sense: Option<[u64; 2]>,
    /// gen2_state rewritten at a mark: the senses' `Target` then (net id, 0 = none) and
    /// `lastTargetTime` (f64 bits).
    #[serde(default)]
    pub mark_target: Option<[u64; 2]>,
    /// gen2_state rewritten at a mark: the animal's `health` then (f32 bits).
    #[serde(default)]
    pub health: Option<u32>,
    /// gen2_state rewritten at a mark: the FSM's `nextRefreshTime`, `_lastTickTime` (f64 bits; -1 =
    /// none) and each `Trans_NoPlayerConnectionsInRange` as (declaring state, last check's
    /// `Time.time` f32 bits with 0 = never evaluated, `noPlayersInRange`) (tools/tap Gen2PhaseTap.cs).
    #[serde(default)]
    pub fsm: Option<[u64; 2]>,
    /// gen2_state: rewritten at the window's start mark, with the animal's pose then (f32 bits; the
    /// rotation as euler degrees).
    #[serde(default)]
    pub start: bool,
    #[serde(default)]
    pub mark_pos: Option<[u32; 3]>,
    #[serde(default)]
    pub mark_rot: Option<[u32; 3]>,
    /// A critter's `TimeSinceLastInterest` (the `Time.time` it counts from, f32 bits).
    #[serde(default)]
    pub interest: Option<u32>,
    /// gen2_state: the agent's `currentSpeed` and `dampVelocity` at the entry (f32 bits; absent in
    /// captures before fix-wolfacq: the restore starts from rest).
    #[serde(default)]
    pub speed: Option<u32>,
    #[serde(default)]
    pub damp: Option<u32>,
    #[serde(default)]
    pub checks: Vec<(String, u32, bool)>,
    /// horse_decay: `MaxHealth()` and the unsaved (lastRiddenTime, lastEatTime, nextDecayTime).
    #[serde(default)]
    pub max: Option<u32>,
    #[serde(default)]
    pub unsaved: Option<[u32; 3]>,
    /// relations: vanilla's `realtimeSinceStartup` (f32 bits).
    #[serde(default)]
    pub rt: Option<u32>,
    /// save_rt: how many of `ClockPins::frames` ran before this save.
    #[serde(default)]
    pub fi: Option<u32>,
    /// entity_decay: `decayVariance` (f32 bits).
    #[serde(default)]
    pub var: Option<u32>,
    /// herd_state / overgraze: the pose then (f32 bits); herd_state's FSM state; herd_flag's
    /// entity flag and value.
    #[serde(default)]
    pub pos: Option<[u32; 3]>,
    #[serde(default)]
    pub rot: Option<[u32; 3]>,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub bit: Option<i32>,
    #[serde(default)]
    pub on: Option<bool>,
    /// relations: the run's `lastSeenTime` writes, (other SteamID, f32 bits) (`notify::contacts_clock`);
    /// loot: the refreshed contents, (uid, itemid as u32).
    #[serde(default)]
    pub pairs: Vec<[u64; 2]>,
    /// relations: `pairs` were recorded (an empty list then means nobody was seen).
    #[serde(default)]
    pub seen: bool,
    /// set_seen: the other player's SteamID (`rt` = its `lastSeenTime`).
    #[serde(default)]
    pub other: Option<u64>,
    /// save_seen: the realtime each `ToProto` read, in serialization order (f32 bits).
    #[serde(default)]
    pub rts: Vec<u32>,
    /// until: a `RealTimeUntil`'s target (f32 bits; `rt` = the realtime the save read).
    #[serde(default)]
    pub until: Option<u32>,
    /// body: `eyes.bodyRotation` (site in `state`); save_body: the rotation and velocities (f32 bits).
    #[serde(default)]
    pub q: Option<[u32; 4]>,
    #[serde(default)]
    pub v: Option<[u32; 3]>,
    #[serde(default)]
    pub w: Option<[u32; 3]>,
    /// launch / save_body: vanilla's PhysX RigidSim ID (`item_physics::physx::ids`).
    #[serde(default)]
    pub rid: Option<u32>,
    /// inventory: when the replay sends the last packet vanilla read before the run (pins' clock seconds).
    #[serde(default)]
    pub after: Option<f64>,
    /// inventory: when vanilla ran it, a few ms into its frame (pins' clock seconds).
    #[serde(default)]
    pub ran: Option<f64>,
}
