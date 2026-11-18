//! `rsf.pins` `clock_ticks` (tools/replay clock_ticks.rs): vanilla's recorded ticks per kind and
//! entity, and the state ours advances from them. Kept inside `SpawnPins` (no new resource or
//! component: either would reorder unrelated queries, see `entity::net_cached`).

use std::collections::{HashMap, VecDeque};

use rsf_physics::{Vec3, v3};
use serde::Deserialize;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Tick {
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

pub fn vec3(bits: [u32; 3]) -> Vec3 {
    v3(f32::from_bits(bits[0]), f32::from_bits(bits[1]), f32::from_bits(bits[2]))
}

/// `AutoTurret`'s idle aim.
#[derive(Debug, Clone, Copy)]
pub struct Turret {
    pub aim: Vec3,
    pub target: Vec3,
    pub last_sent: Vec3,
}

/// `TickableNeed` (needValue, NextTick) per need.
pub type Needs = Vec<(f32, f32)>;

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ClockPins {
    /// The recording's tap had the clock hooks: ours runs these clocks only then.
    #[serde(default)]
    pub recorded: bool,
    #[serde(default)]
    pub turret: HashMap<String, VecDeque<Tick>>,
    #[serde(default)]
    pub decay: HashMap<String, VecDeque<Tick>>,
    #[serde(default)]
    pub spoil: HashMap<String, VecDeque<Tick>>,
    #[serde(default)]
    pub needs: HashMap<String, VecDeque<Tick>>,
    #[serde(default)]
    pub vending: HashMap<String, VecDeque<Tick>>,
    #[serde(default)]
    pub horse_decay: HashMap<String, VecDeque<Tick>>,
    /// Keyed by SteamID: `RelationshipUpdateQueue` runs (`notify::contacts_seen`).
    #[serde(default)]
    pub relations: HashMap<String, VecDeque<Tick>>,
    /// `StartLootRefreshCountdown`'s length (`dt`), per net id (`loot::refresh`).
    #[serde(default)]
    pub loot: HashMap<String, VecDeque<Tick>>,
    /// A save's running countdown: `unsaved` = (started, length, saved remainder) (`loot::refresh`).
    #[serde(default)]
    pub save_loot: HashMap<String, VecDeque<Tick>>,
    /// A livestock dung timer's (re)start, its duration (`dt`), per net id (`persist::clocks`).
    #[serde(default)]
    pub dung: HashMap<String, VecDeque<Tick>>,
    /// Restored entities' decay runs (tools/replay decay_ticks.rs, `clocks::decay`).
    #[serde(default)]
    pub entity_decay: HashMap<String, VecDeque<Tick>>,
    #[serde(default)]
    pub vehicle_decay: HashMap<String, VecDeque<Tick>>,
    #[serde(default)]
    pub demolish_stop: HashMap<String, VecDeque<Tick>>,
    #[serde(default)]
    pub rotate_stop: HashMap<String, VecDeque<Tick>>,
    /// The unseen livestock FSM's state entries and flag changes, per net id (`livestock::herd`).
    #[serde(default)]
    pub herd_state: HashMap<String, VecDeque<Tick>>,
    #[serde(default)]
    pub herd_flag: HashMap<String, VecDeque<Tick>>,
    /// Gen2 animals' FSM state entries, `s0` = the Random state before each
    /// (`animal::brain::restore`; later ones are vanilla's for `replay aicmp` only).
    #[serde(default)]
    pub gen2_state: HashMap<String, VecDeque<Tick>>,
    /// A livestock animal's save cache built with its pose then (`livestock::save_pose`).
    #[serde(default)]
    pub herd_pose: HashMap<String, VecDeque<Tick>>,
    /// The senses' familiarity credits per net id (`livestock::familiarity`).
    #[serde(default)]
    pub herd_familiar: HashMap<String, VecDeque<Tick>>,
    /// Their latest pose (pos, rot: f32 bits) per net id.
    #[serde(skip)]
    pub cached_poses: HashMap<u64, ([u32; 3], [u32; 3])>,
    /// `OvergrazedArea.MarkOvergrazed` spawns, by vanilla's net id (`livestock::overgrazed`).
    #[serde(default)]
    pub overgraze: HashMap<String, VecDeque<Tick>>,
    /// `DepletedArea.KillMe` runs, per net id.
    #[serde(default)]
    pub depleted_kill: HashMap<String, VecDeque<Tick>>,
    /// A ground vehicle's `DoCollisionDamage` per net id: `other` = hitEntity, `dt` = damage
    /// bits (`vehicle::car_damage`).
    #[serde(default)]
    pub car_damage: HashMap<String, VecDeque<Tick>>,
    /// A helicopter's `DelayedImpactDamage` per net id: `dt` = `pendingImpactDamage`, `max` =
    /// `MaxHealth()` bits (`vehicle::heli_damage`).
    #[serde(default)]
    pub heli_damage: HashMap<String, VecDeque<Tick>>,
    /// Per SteamID, when vanilla's `ValidateAgainstTerrain` checked the player, pins' clock
    /// seconds ascending (`super::terrain_check_due`; independent of `recorded`).
    #[serde(default)]
    pub terrain_checks: HashMap<String, Vec<f64>>,
    /// Per net id, realtime (`rt`) when each save serialized it (`super::save_clock`).
    #[serde(default)]
    pub save_rt: HashMap<String, VecDeque<Tick>>,
    /// A replayed player's `save_rt` by SteamID (ours gives a window-created player another id).
    #[serde(default)]
    pub save_rt_user: HashMap<String, VecDeque<Tick>>,
    /// SeenClockTap's `SetSeen` writes by owner SteamID, and the RelationshipManager saves' reads
    /// by net id (`notify::contacts_clock`).
    #[serde(default)]
    pub set_seen: HashMap<String, VecDeque<Tick>>,
    #[serde(default)]
    pub save_seen: HashMap<String, VecDeque<Tick>>,
    /// `BasePlayer.Save`'s `timeUntilLoadingExpires` per net id, and by SteamID like `save_rt_user`
    /// (`save_clock::loading_read`).
    #[serde(default)]
    pub until: HashMap<String, VecDeque<Tick>>,
    #[serde(default)]
    pub until_user: HashMap<String, VecDeque<Tick>>,
    /// BodyTap: each player's `eyes.bodyRotation` at a launch, a corpse or a marker, by SteamID
    /// (`entity::body_facing`); dropped bodies' pose and velocities at each save, by net id
    /// (`item_physics::physx::saved`).
    #[serde(default)]
    pub body: HashMap<String, VecDeque<Tick>>,
    #[serde(default)]
    pub save_body: HashMap<String, VecDeque<Tick>>,
    /// BodyTap: each dropped item's, bag's and corpse's spawn, by net id (`physx::grid`).
    #[serde(default)]
    pub launch: HashMap<String, VecDeque<Tick>>,
    /// `Time.deltaTime` (f32 bits) of each frame a `HalloweenDungeon.Update` ran, in order.
    #[serde(default)]
    pub frames: Vec<u32>,
    /// Vanilla's wall clock: [`Time.time`, wall − `Time.time` from then on] (`persist::epoch_at`).
    #[serde(default)]
    pub wall: Vec<[f64; 2]>,
    /// How late the replay delivers a client packet after its stamp (seconds): frames shift with it.
    #[serde(default)]
    pub frame_lag: f64,
    /// Each `frames` run as [its first index in `frames`, its first frame's `Time.time` bits].
    #[serde(default)]
    pub frame_runs: Vec<[u32; 2]>,
    /// Vanilla's `Time.time` at the pins' clock origin: frames run on the pins' clock, as packets.
    #[serde(default)]
    pub frame_origin: Option<f64>,
    /// EnvSync's networked `dateTime`: (index in `frames` of vanilla's frame then, value) (`tod_phase`).
    #[serde(default)]
    pub tod: Vec<(u32, i64)>,
    /// The same as (send time on the pins' clock, value), for captures without `frames`.
    #[serde(default)]
    pub tod_t: Vec<(f64, i64)>,
    /// Per `draws` site, each call's loot container (`loot` records; `rand::Draws::tagged`).
    #[serde(default)]
    pub draw_tags: HashMap<String, Vec<u64>>,
    /// Each tag's `SpawnLoot` on the pins' clock (`loot::refresh::draw_scope`).
    #[serde(default)]
    pub draw_tag_times: HashMap<String, f64>,
    #[serde(skip)]
    pub turrets: HashMap<u64, Turret>,
    #[serde(skip)]
    pub sentries: super::sentry::Sentries,
    /// `MonumentBlocker.gracePeriodTimer` per net id.
    #[serde(skip)]
    pub grace: HashMap<u64, f32>,
    #[serde(skip)]
    pub animals: HashMap<u64, Needs>,
    /// `NPCVendingMachine.timeToNextSalesUpdate` per net id.
    #[serde(skip)]
    pub sales: HashMap<u64, f32>,
    /// Spoil job dts on items ours has not created yet (`spoil::spoil`).
    #[serde(skip)]
    pub spoil_pending: HashMap<u64, Vec<f32>>,
    #[serde(skip)]
    pub spoil_index: super::spoil::Index,
    /// Vanilla's uid → ours' for a pinned item ours had to give another uid (`chicken::spawn_egg`).
    #[serde(skip)]
    pub spoil_alias: HashMap<u64, u64>,
    /// Whether the capture has HerdTap's records (herd state, familiarity credits), taken before
    /// the queues drain.
    #[serde(skip)]
    pub herd_recorded: Option<bool>,
    #[serde(skip)]
    pub familiar_recorded: Option<bool>,
    #[serde(skip)]
    pub spoil_recorded: Option<bool>,
}

impl ClockPins {
    /// HerdTap's records exist: they also pin the loaded overgrazed areas' expiry. Every window
    /// has herd state entries (a herd changes state within seconds).
    pub fn herd_recorded(&mut self) -> bool {
        *self.herd_recorded.get_or_insert(!self.herd_state.is_empty() || !self.herd_flag.is_empty())
    }

    /// Credits recorded: an older capture's forgetting without them would undo vanilla's credits.
    pub fn familiar_recorded(&mut self) -> bool {
        *self.familiar_recorded.get_or_insert(!self.herd_familiar.is_empty())
    }

    /// The spoil queue's jobs are recorded: ours runs them, not its own (`spoil_queue`).
    pub fn spoil_recorded(&mut self) -> bool {
        *self.spoil_recorded.get_or_insert(self.recorded && !self.spoil.is_empty())
    }
}

pub use super::due::{Now, due};
