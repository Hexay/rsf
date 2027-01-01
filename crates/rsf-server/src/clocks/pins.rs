//! `rsf.pins` `clock_ticks` (tools/replay clock_ticks.rs): vanilla's recorded ticks per kind and
//! entity, and the state ours advances from them. Kept inside `SpawnPins` (no new resource or
//! component: either would reorder unrelated queries, see `entity::net_cached`).

use std::collections::{HashMap, VecDeque};

use rsf_physics::{Vec3, v3};
use serde::Deserialize;

pub use super::tick::Tick;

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

/// A `PersistentObjectWorkQueue`'s `workList` (net ids, 0 = none) and `currentIndex`.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct FsmOrder {
    pub at: usize,
    pub ids: Vec<u64>,
}

/// A jittered invoke as the window save found it (f32 bits): `at` its due on the handler's curList,
/// or `initial` while still on addList; its `repeat` and `random`.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct InvokeAt {
    pub at: Option<u32>,
    pub initial: Option<u32>,
    pub repeat: Option<u32>,
    pub random: Option<u32>,
    /// NetworkPositionTick's `ticksSinceStopped` and `transform.hasChanged` then.
    pub stopped: Option<u8>,
    pub changed: Option<bool>,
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
    /// Keyed by SteamID: the same runs off probe records, as (pins' clock, deltaSeconds bits) (tools/replay probe_relations.rs).
    #[serde(default)]
    pub relation_probes: HashMap<String, VecDeque<(f64, u32)>>,
    #[serde(default)]
    pub shuffle: HashMap<String, VecDeque<Tick>>,
    /// Keyed by SteamID: `BasePlayer.InventoryUpdate` runs (`entity::inventory`).
    #[serde(default)]
    pub inventory: HashMap<String, VecDeque<Tick>>,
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
    /// A livestock attack's `DoDamage` input: the senses' target and its pose then (`livestock::kick`).
    #[serde(default)]
    pub herd_blow: HashMap<String, VecDeque<Tick>>,
    /// The pinned livestock attacks scheduled by `herd_state` entries (`livestock::kick`).
    #[serde(skip)]
    pub kicks: crate::livestock::kick::Kicks,
    /// Gen2 animals' FSM state entries, `s0` = the Random state before each
    /// (`animal::brain::restore`; later ones are vanilla's for `replay aicmp` only).
    #[serde(default)]
    pub gen2_state: HashMap<String, VecDeque<Tick>>,
    /// Gen2 FSMs vanilla's work queue budget left unrun in a frame (`animal::brain::queue`).
    #[serde(default)]
    pub fsm_skip: HashMap<String, VecDeque<Tick>>,
    /// The window save's work queues by name (`default`, `critter`) (`animal::brain::queue::seed`).
    #[serde(default)]
    pub fsm_order: HashMap<String, FsmOrder>,
    /// Each network group's member net ids in vanilla's slot order at the window start (`entity::groups::seed_order`).
    #[serde(default)]
    pub group_order: HashMap<String, Vec<u64>>,
    /// Per `group_order` id: [prefab id, world position f32 bits] (`group_pins::match_aside`).
    #[serde(default)]
    pub group_members: HashMap<String, Vec<[u32; 4]>>,
    /// The window save's jittered invokes by `<handler>/<net id>/<Type.Method>` (`item_physics::net_position`).
    #[serde(default)]
    pub invoke_at: HashMap<String, InvokeAt>,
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
    /// `SamSite.TargetScan` runs per net id: a restored SAM's first due (`deployable::sam::schedule`).
    #[serde(default)]
    pub sam: HashMap<String, VecDeque<Tick>>,
    #[serde(skip)]
    pub sam_seeded: bool,
    /// A vehicle's `rigidBody.IsSleeping()` per net id (`on`), mounted or not (`vehicle::track_pins::tapped_sleeping`).
    #[serde(default)]
    pub veh_sleep: HashMap<String, VecDeque<Tick>>,
    /// `NpcFoodManager.IsFoodImmobile` per net id (`on`): first read, flips, marks (`animal::brain::detect`).
    #[serde(default)]
    pub food_immobile: HashMap<String, VecDeque<Tick>>,
    /// Key "0": `Time.fixedTime` (`dt` bits) at each marker, `tt` = Time.time (tools/tap FixedGridTap.cs).
    #[serde(default)]
    pub fixed: HashMap<String, VecDeque<Tick>>,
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
    /// The same checks' frames (`Time.time`, ascending), for the frame grid.
    #[serde(default)]
    pub terrain_frames: HashMap<String, Vec<f32>>,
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
    /// The same reads of each `SendRelationshipsFor`, by the player's SteamID.
    #[serde(default)]
    pub send_seen: HashMap<String, VecDeque<Tick>>,
    #[serde(default)]
    pub real_read: HashMap<String, VecDeque<Tick>>, // see clocks::reads
    /// Per SteamID at each marker: `lastPlayerVisibility` as (other SteamID, `Time.time` bits)
    /// `pairs` (`occlusion::seed`).
    #[serde(default)]
    pub occl_seen: HashMap<String, VecDeque<Tick>>,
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
    /// Each frame's `Time.time` bits, as `frames` (replay `clock_ticks::frame_times`). Absent (det
    /// pins): each run's start plus its dts.
    #[serde(default)]
    pub frame_tts: Vec<u32>,
    /// Vanilla's `Time.time` at the pins' clock origin: frames run on the pins' clock, as packets.
    #[serde(default)]
    pub frame_origin: Option<f64>,
    /// A `ServerMgr.DoHeartbeat` of the recording on the pins' clock: its phase (`sim::heartbeat`).
    #[serde(default)]
    pub heartbeat: Option<f64>,
    /// EnvSync's networked `dateTime`: (index in `frames` of vanilla's frame then, value) (`tod_phase`).
    #[serde(default)]
    pub tod: Vec<(u32, i64)>,
    /// The same as (send time on the pins' clock, value), for captures without `frames`.
    #[serde(default)]
    pub tod_t: Vec<(f64, i64)>,
    /// ToD steps between one player's consecutive probed inventory ticks: (frame, frame, steps),
    /// indices in `frames` (`tod_phase`).
    #[serde(default)]
    pub tod_steps: Vec<(u32, u32, i32)>,
    /// EnvSync's networked `engineTime` by its snapshot's `time` (f32 bits) (`entity::save`).
    #[serde(default)]
    pub engine_times: Vec<(u32, u32)>,
    /// Vanilla's realtime − `Time.time` from each `Time.time` (f32 bits) on (`sim::real_time`).
    #[serde(default)]
    pub rt_steps: Vec<(u32, f32)>,
    /// `WaterSystem.WaveTime` and the mainland's `OceanScale` a vector recorded (`world::ocean_waves`); never a replay's.
    #[serde(skip)]
    pub wave_time: Option<f32>,
    #[serde(skip)]
    pub ocean_scale: Option<f32>,
    /// Each disk save's `TOD_Time.timeFraction` (f32 bits) with the `dateTime` it saved (ClockTap `tod_frac`).
    #[serde(default)]
    pub tod_frac: Vec<(u32, i64)>,
    /// Vanilla's end save: its `Time.time` (f32 bits) and the `dateTime` it saved (`tod_phase`).
    #[serde(default)]
    pub tod_end: Option<(u32, i64)>,
    /// Per `draws` site, each call's loot container (`loot` records; `rand::Draws::tagged`).
    #[serde(default)]
    pub draw_tags: HashMap<String, Vec<u64>>,
    /// Each tag's `SpawnLoot` on the pins' clock (`loot::refresh::draw_scope`).
    #[serde(default)]
    pub draw_tag_times: HashMap<String, f64>,
    /// At the window's start mark, per net id: (`conditionUnsentHealth` bits, unsaved;
    /// `DecayStarted`, saved: a cross-check) (tools/replay clock_ticks/livestock.rs).
    #[serde(default)]
    pub livestock_cond: HashMap<u64, (u32, bool)>,
    /// At the window's start mark, `OvergrazedArea.GrazedCells` (static, unsaved) in enumeration
    /// order: (cell [x, z], Count, LastGrazed's Time.time bits) (tools/replay clock_ticks/graze.rs).
    #[serde(default)]
    pub overgraze_cell: Vec<([i32; 2], i32, u32)>,
    /// At the window's start mark, `FishLookup.AvailableFish` (static, unsaved), itemids in array order
    /// (tools/replay clock_ticks/fish.rs).
    #[serde(default)]
    pub fish_order: Vec<i32>,
    #[serde(skip)]
    pub turrets: HashMap<u64, Turret>,
    /// The frame's `SendAimDir` runs, until `InvokeHandler.LateUpdate` (`super::turret::late_sends`).
    #[serde(skip)]
    pub late_aims: Vec<u64>,
    #[serde(skip)]
    pub sentries: super::sentry::Sentries,
    /// `MonumentBlocker.gracePeriodTimer` per net id.
    #[serde(skip)]
    pub grace: HashMap<u64, f32>,
    #[serde(skip)]
    pub animals: HashMap<u64, Needs>,
    #[serde(skip)]
    pub conditions: HashMap<u64, crate::livestock::condition::Condition>,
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
    #[serde(skip)]
    pub needs_recorded: Option<bool>,
}

pub use super::due::{Now, due};
