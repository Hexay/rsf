//! `BoatBuildingStation` (BoatBuildingStation.cs:237-880, 1214-1313): the per-player station list,
//! the station grid lookups and auto close. Live spawn, edit mode, cooldowns and the RPCs are
//! `deployable::boat_station`. Breadth pass: unwired; engine calls are [`StationEffect`]s, the
//! build-area queries (`Vis.Entities` over the area OBB) are values.

use std::collections::HashMap;
use std::fmt::Write as _;

use bevy_ecs::prelude::*;
use rsf_ai::spatial::Grid;
use rsf_physics::Vec3;
use rsf_proto::generated::protobuf::BoatBuildingStation as ProtoBoatBuildingStation;

/// The stations' statics: `bbsPerPlayer`, `max_bbs`, `serverStations`, the global cooldown and convars.
#[derive(Resource)]
pub struct BoatStations {
    pub per_player: HashMap<u64, Vec<u64>>,
    pub max_bbs: i32,
    /// `serverStations` (`Grid<BoatBuildingStation>()`: 32 m cells), by net id.
    pub server_stations: Grid<u64>,
    pub next_global_edit_finish_use_time: f32,
    pub global_edit_finish_use_interval: f32,
    pub edit_finish_use_interval: f32,
    pub log_boat_building_events: bool,
    pub auto_close_player_check_interval: f32,
    pub auto_close_player_check_trigger_count: i32,
}

impl Default for BoatStations {
    fn default() -> Self {
        Self {
            per_player: HashMap::new(),
            max_bbs: 1,
            server_stations: Grid::new(32, 8096.0),
            next_global_edit_finish_use_time: 0.0,
            global_edit_finish_use_interval: 0.0,
            edit_finish_use_interval: 5.0,
            log_boat_building_events: false,
            auto_close_player_check_interval: 150.0,
            auto_close_player_check_trigger_count: 2,
        }
    }
}

/// One station's server fields.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StationState {
    pub net_id: u64,
    pub flags: i32,
    pub last_interaction_time: f32,
    pub auto_close_pass_count: i32,
    pub bbs_owner_id: u64,
    pub clear_cooldown_invoking: bool,
    pub check_auto_close_invoking: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StationInvoke {
    ClearCooldown,
    CheckAutoClose,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StationEffect {
    Invoke { what: StationInvoke, delay: f32 },
    InvokeRandomized { what: StationInvoke, delay: f32, repeat: f32, random: f32 },
    CancelInvoke(StationInvoke),
    SendNetworkUpdate,
    /// `TimedExplosive.UnStick()` on this child.
    UnStick(u64),
    /// `ConvertPlayerBoatToConstruction` on the single boat in the area: cache its wheel,
    /// `PowerDown(true)`, drop its rigidbody, level it at `Env.oceanlevel` (yaw only), update,
    /// `DistributeHealthAcrossBlocks`, `SwitchToConstruction`, `KilledForEditMode`, orphan children, `Kill`.
    ConvertBoat(u64),
    /// `FinishBuilding()` (no player); its bool result is the caller's.
    FinishBuilding,
    KillGib(u64),
    Log(String),
}

/// port: BoatBuildingStation.GetBBSCount
#[crate::probe::hit]
pub fn get_bbs_count(st: &BoatStations, user_id: u64) -> i32 {
    if user_id == 0 {
        return 0;
    }
    st.per_player.get(&user_id).map_or(0, |v| v.len() as i32)
}

/// port: BoatBuildingStation.IsBBSInList — vanilla tests its own null `out` first: never found.
#[crate::probe::hit]
pub fn is_bbs_in_list(_list: &[u64], _net_id: u64) -> Option<u64> {
    None
}

/// port: BoatBuildingStation.AddToBBSList — adds every time ([`is_bbs_in_list`]).
#[crate::probe::hit]
pub fn add_to_bbs_list(st: &mut BoatStations, id: u64, net_id: u64) {
    let v = st.per_player.entry(id).or_default();
    if is_bbs_in_list(v, net_id).is_none() {
        v.push(net_id);
    }
}

/// port: BoatBuildingStation.DoServerDestroy — after the base's.
#[crate::probe::hit]
pub fn do_server_destroy(s: &StationState, st: &mut BoatStations) {
    if let Some(v) = st.per_player.get_mut(&s.bbs_owner_id)
        && let Some(i) = v.iter().position(|&n| n == s.net_id)
    {
        v.remove(i);
    }
    st.server_stations.remove(&s.net_id);
}

/// port: BoatBuildingStation.OnPlaced — `OwnerID` = the player's (the caller's).
#[crate::probe::hit]
pub fn on_placed(s: &mut StationState, st: &mut BoatStations, user_id: u64) -> Vec<StationEffect> {
    let mut out = Vec::new();
    if let Some(v) = st.per_player.get(&user_id)
        && v.len() as i32 >= st.max_bbs
    {
        out.push(StationEffect::KillGib(v[0]));
    }
    s.bbs_owner_id = user_id;
    add_to_bbs_list(st, user_id, s.net_id);
    out
}

/// port: BoatBuildingStation.Save — server only.
#[crate::probe::hit]
pub fn save(s: &StationState) -> ProtoBoatBuildingStation {
    ProtoBoatBuildingStation { owner_id: s.bbs_owner_id }
}

/// port: BoatBuildingStation.Load — server only.
#[crate::probe::hit]
pub fn load(s: &mut StationState, st: &mut BoatStations, msg: Option<&ProtoBoatBuildingStation>) {
    if let Some(m) = msg {
        s.bbs_owner_id = m.owner_id;
        add_to_bbs_list(st, s.bbs_owner_id, s.net_id);
    }
}

/// port: BoatBuildingStation.StartGlobalEditFinishCoolDown
#[crate::probe::hit]
pub fn start_global_edit_finish_cool_down(st: &mut BoatStations, now: f32) {
    st.next_global_edit_finish_use_time = now + st.global_edit_finish_use_interval;
}

/// port: BoatBuildingStation.SetLastInteractionTime
#[crate::probe::hit]
pub fn set_last_interaction_time(s: &mut StationState, now: f32) {
    s.last_interaction_time = now;
}

/// A player as the log line names it.
pub struct LogPlayer<'a> {
    pub display_name: &'a str,
    pub user_id: u64,
}

/// port: BoatBuildingStation.LogBuildingEvent — `boat_spawn_time` = the boat's `boatSpawnTime`.
/// TODO(exact): `Vector3.ToString()` ("(x.xx, y.yy, z.zz)", F2) and float `ToString()` formats.
#[crate::probe::hit]
pub fn log_building_event(st: &BoatStations, pos: Vec3, player: Option<LogPlayer>, boat_spawn_time: Option<f32>, message: &str, now: f32) -> Option<String> {
    if !st.log_boat_building_events {
        return None;
    }
    let mut b = String::new();
    let _ = write!(b, "{message} ({:.2}, {:.2}, {:.2})", pos.x, pos.y, pos.z);
    if let Some(p) = player {
        let _ = write!(b, ". {} - {}.", p.display_name, p.user_id);
    }
    if let Some(t) = boat_spawn_time {
        let _ = write!(b, ". Boat alive time: {}s", now - t);
    }
    tracing::info!("{b}");
    Some(b)
}

/// port: BoatBuildingStation.CheckAutoClose — `trigger_players` = `AutoClosePlayerTrigger.contents`
/// count, `area_entities` = every entity in the build area; `finish` runs `FinishBuilding()`.
#[crate::probe::hit]
pub fn check_auto_close(
    s: &mut StationState,
    st: &BoatStations,
    trigger_players: usize,
    area_entities: usize,
    pos: Vec3,
    now: f32,
    finish: impl FnOnce() -> bool,
) -> Vec<StationEffect> {
    let mut out = Vec::new();
    if trigger_players != 0 {
        s.auto_close_pass_count = 0;
        return out;
    }
    if area_entities > 1 {
        s.auto_close_pass_count = 0;
        return out;
    }
    s.auto_close_pass_count += 1;
    if s.auto_close_pass_count >= st.auto_close_player_check_trigger_count {
        if let Some(l) = log_building_event(st, pos, None, None, "Finish building requested by CheckAutoClose.", now) {
            out.push(StationEffect::Log(l));
        }
        if finish() && std::mem::take(&mut s.check_auto_close_invoking) {
            out.push(StationEffect::CancelInvoke(StationInvoke::CheckAutoClose));
        }
    }
    out
}

/// port: BoatBuildingStation.GetPlayerBoats — the area's `PlayerBoat`s (layer mask 134217728);
/// `boats_in_area` is that `Vis.Entities` result.
#[crate::probe::hit]
pub fn get_player_boats(boats_in_area: &[u64]) -> Vec<u64> {
    boats_in_area.to_vec()
}

/// port: BoatBuildingStation.ConvertPlayerBoatToConstruction — only with exactly one boat.
#[crate::probe::hit]
pub fn convert_player_boat_to_construction(boats_in_area: &[u64]) -> Option<StationEffect> {
    match get_player_boats(boats_in_area)[..] {
        [b] => Some(StationEffect::ConvertBoat(b)),
        _ => None,
    }
}

/// port: BoatBuildingStation.OnFlagsChanged — the base's only.
#[crate::probe::hit]
pub fn on_flags_changed(_old: i32, _next: i32) {}

/// port: BoatBuildingStation.GetStationIntersectingOBB — server grid query of radius max(extents)
/// around the OBB, the first whose build area `intersects`.
#[crate::probe::hit]
pub fn get_station_intersecting_obb(st: &BoatStations, pos: Vec3, extents: Vec3, intersects: impl Fn(u64) -> bool) -> Option<u64> {
    let radius = extents.x.max(extents.y).max(extents.z);
    let mut found = Vec::new();
    st.server_stations.query(pos.x, pos.z, radius, &mut found);
    found.into_iter().find(|&s| intersects(s))
}

/// port: BoatBuildingStation.GetStationOverlappingPosition — 40 m grid query, the first with `pos`
/// inside its (padded) build area.
#[crate::probe::hit]
pub fn get_station_overlapping_position(st: &BoatStations, pos: Vec3, inside: impl Fn(u64) -> bool) -> Option<u64> {
    let mut found = Vec::new();
    st.server_stations.query(pos.x, pos.z, 40.0, &mut found);
    found.into_iter().find(|&s| inside(s))
}

/// port: BoatBuildingStation.GetForPosition — `area_triggers` = the `TriggerBoatBuildingArea`s from
/// `Vis.Components(position, 4, layer 262144)`, as their entity's station net id (None: not a station).
#[crate::probe::hit]
pub fn get_for_position(area_triggers: &[Option<u64>]) -> Option<u64> {
    area_triggers.iter().find_map(|t| *t)
}

/// port: BoatBuildingStation.GetForPlayer — [`get_for_position`] at the player's position.
#[crate::probe::hit]
pub fn get_for_player(area_triggers_at_player: &[Option<u64>]) -> Option<u64> {
    get_for_position(area_triggers_at_player)
}
