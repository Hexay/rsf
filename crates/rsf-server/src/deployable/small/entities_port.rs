//! Small entity virtuals: `TinCanAlarm` save and trip test, `PatternFirework` save/init/RPC table,
//! map markers, `LockedByEntCrate`, `FreeableLootContainer`, `SpiderWeb`, `VehicleVendor`,
//! `SearchLight`, `ReactiveTarget` (their .cs). Breadth pass: unwired.

use rsf_physics::Vec3;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{
    LockedByEntCrate as ProtoLockedCrate, MissionMapMarker, PatternFirework as ProtoPatternFirework, PatternFireworkDesign,
    TinCanAlarm as ProtoTinCan,
};
use rsf_proto::generated::unityengine::Vector3 as PVector3;

use crate::base::flags::{LOCKED, ON, ON_FIRE, RESERVED1, RESERVED2, RESERVED3, RESERVED4};

fn set(flags: &mut i32, flag: i32, on: bool) {
    *flags = if on { *flags | flag } else { *flags & !flag };
}

/// port: TinCanAlarm.Save — `loaded_ammo` = the loaded ammo's item id (0 none).
#[crate::probe::hit]
pub fn tin_can_save(end_point: Vec3, loaded_ammo: Option<i32>) -> ProtoTinCan {
    ProtoTinCan { end_point: PVector3 { x: end_point.x, y: end_point.y, z: end_point.z }, loaded_ammo_item_def_id: loaded_ammo.unwrap_or(0) }
}

/// What tripped the wire, as `OnObjectAdded` classifies it (after the mounted/parent lift).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WireTouch {
    /// The entity (a mounted player's mount, else the root parent if any).
    pub entity: u64,
    /// `BuildingBlock` hit with the wire through walls: the wire is cut instead.
    pub block_through_wall: bool,
    /// Player, door, NPC, vehicle, elevator or lift.
    pub triggers: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireOutcome {
    None,
    CutWire,
    TriggerAlarm,
}

/// `TinCanAlarm`'s last trigger (debounce).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TinCanTrigger {
    pub last_trigger_time: f32,
    pub last_trigger_entity: Option<u64>,
}

/// port: TinCanAlarm.OnObjectAdded — the same entity re-trips only after 1 s (`realtime`).
#[crate::probe::hit]
pub fn tin_can_on_object_added(s: &mut TinCanTrigger, touch: Option<WireTouch>, realtime: f32) -> WireOutcome {
    let Some(t) = touch else { return WireOutcome::None };
    if t.block_through_wall {
        return WireOutcome::CutWire;
    }
    let debounced = realtime - s.last_trigger_time < 1.0 && s.last_trigger_entity == Some(t.entity);
    if !debounced && t.triggers {
        s.last_trigger_time = realtime;
        s.last_trigger_entity = Some(t.entity);
        return WireOutcome::TriggerAlarm;
    }
    WireOutcome::None
}

/// port: TinCanAlarm.OnObjects — empty.
#[crate::probe::hit]
pub fn tin_can_on_objects() {}

/// `PatternFirework.FuseLength.Medium`.
pub const FUSE_MEDIUM: i32 = 1;

/// port: PatternFirework.ServerInit — after `MortarFirework.ServerInit`: a medium fuse.
#[crate::probe::hit]
pub fn pattern_firework_server_init() -> i32 {
    FUSE_MEDIUM
}

/// port: PatternFirework.Save
#[crate::probe::hit]
pub fn pattern_firework_save(design: Option<&PatternFireworkDesign>, shell_fuse_length: i32) -> ProtoPatternFirework {
    ProtoPatternFirework { design: design.map(|d| Box::new(d.clone())), shell_fuse_length }
}

/// A `PatternFirework` RPC and its guards: (name, calls per second, `IsVisible` distance).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FireworkRpc {
    pub name: &'static str,
    pub calls_per_second: u64,
    /// `ServerSetFireworkDesign` reads under `UseRepeatedElementLimit(35)`.
    pub repeated_element_limit: Option<u32>,
}

/// port: PatternFirework.OnRpcMessage — the RPC table (None: `MortarFirework`'s). Every entry is
/// also `IsVisible(3)`-guarded.
#[crate::probe::hit]
pub fn pattern_firework_rpc(rpc: u32) -> Option<FireworkRpc> {
    match rpc {
        3_850_129_568 => Some(FireworkRpc { name: "ServerSetFireworkDesign", calls_per_second: 5, repeated_element_limit: Some(35) }),
        2_132_764_204 => Some(FireworkRpc { name: "SetShellFuseLength", calls_per_second: 5, repeated_element_limit: None }),
        2_760_408_151 => Some(FireworkRpc { name: "StartOpenDesigner", calls_per_second: 5, repeated_element_limit: None }),
        _ => None,
    }
}

/// port: MapMarker.InitShared — server markers join `serverMapMarkers` once.
#[crate::probe::hit]
pub fn map_marker_init_shared(markers: &mut Vec<u64>, id: u64) {
    if !markers.contains(&id) {
        markers.push(id);
    }
}

/// port: MapMarker.DestroyShared
#[crate::probe::hit]
pub fn map_marker_destroy_shared(markers: &mut Vec<u64>, id: u64) {
    if let Some(i) = markers.iter().position(|&m| m == id) {
        markers.remove(i);
    }
}

/// port: MapMarkerExplosion.SetDuration — minutes; (re)starts `DelayedDestroy` (the returned delay, s).
#[crate::probe::hit]
pub fn explosion_set_duration(duration: &mut f32, new_duration: f32) -> f32 {
    *duration = new_duration;
    (f64::from(*duration) * 60.0) as f32
}

/// port: MapMarkerExplosion.DelayedDestroy — `Kill()` (the caller's).
#[crate::probe::hit]
pub fn explosion_delayed_destroy() {}

/// `MapMarkerMissionProvider`'s assignment.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MissionMarker {
    pub mission_provider_net_id: u64,
    pub missions: Vec<u32>,
    pub name_token: Option<String>,
}

/// port: MapMarkerMissionProvider.AssignMissions — mission ids in order.
#[crate::probe::hit]
pub fn assign_missions(m: &mut MissionMarker, provider: u64, missions: &[u32], name_token: Option<&str>) {
    m.mission_provider_net_id = provider;
    m.missions = missions.to_vec();
    m.name_token = name_token.map(str::to_owned);
}

/// port: MapMarkerMissionProvider.Save
#[crate::probe::hit]
pub fn mission_marker_save(m: &MissionMarker) -> MissionMapMarker {
    MissionMapMarker {
        mission_provider_net_id: NetworkableId(m.mission_provider_net_id),
        mission_ids: m.missions.clone(),
        name_token: m.name_token.clone(),
    }
}

/// port: LockedByEntCrate.Save — disk only, with a valid locking entity.
#[crate::probe::hit]
pub fn locked_crate_save(for_disk: bool, locking_ent: Option<u64>) -> Option<ProtoLockedCrate> {
    locking_ent.filter(|_| for_disk).map(|id| ProtoLockedCrate { locking_ent_id: NetworkableId(id) })
}

/// port: LockedByEntCrate.SetLocked — OnFire and Locked together; true = changed.
#[crate::probe::hit]
pub fn locked_crate_set_locked(flags: &mut i32, locked: bool) -> bool {
    let old = *flags;
    set(flags, ON_FIRE, locked);
    set(flags, LOCKED, locked);
    *flags != old
}

/// port: FreeableLootContainer.GetRB — the cached rigidbody (its kinematic flag here).
#[crate::probe::hit]
pub fn freeable_get_rb(kinematic: &mut bool) -> &mut bool {
    kinematic
}

/// port: FreeableLootContainer.ServerInit — rigidbody kinematic, buoyancy off (scale 0),
/// then `LootContainer.ServerInit`; a `skinOverride` becomes the skin (+ update).
#[crate::probe::hit]
pub fn freeable_server_init(kinematic: &mut bool, skin_override: u64) -> Option<u64> {
    *freeable_get_rb(kinematic) = true;
    (skin_override != 0).then_some(skin_override)
}

/// port: SpiderWeb.Fresh — none of Reserved1..4 set.
#[crate::probe::hit]
pub fn spider_web_fresh(flags: i32) -> bool {
    flags & (RESERVED1 | RESERVED2 | RESERVED3 | RESERVED4) == 0
}

/// port: SpiderWeb.ServerInit — after the base's: a fresh web picks one of four looks
/// (`Random.Range(0, 4)`). Returns the new flags.
#[crate::probe::hit]
pub fn spider_web_server_init(flags: i32, range_int: impl FnOnce(i32, i32) -> i32) -> i32 {
    if !spider_web_fresh(flags) {
        return flags;
    }
    let f = match range_int(0, 4) {
        1 => RESERVED2,
        2 => RESERVED3,
        3 => RESERVED4,
        _ => RESERVED1,
    };
    flags | f
}

/// port: VehicleVendor.SellsThrough — any conversation action's broadcast the spawner spawns for.
#[crate::probe::hit]
pub fn vehicle_vendor_sells_through(broadcasts: &[&str], spawns_for: impl Fn(&str) -> bool) -> bool {
    broadcasts.iter().any(|b| spawns_for(b))
}

/// port: VehicleVendor.ServerInit — after `NPCTalking.ServerInit`: `FindVehicleSpawner()` (the caller's).
#[crate::probe::hit]
pub fn vehicle_vendor_server_init() {}

/// port: SearchLight.ResetState — the aim (no base call).
#[crate::probe::hit]
pub fn search_light_reset_state(aim_dir: &mut Vec3) {
    *aim_dir = Vec3::ZERO;
}

/// port: SearchLight.OnDied — On off (an update when it changed), then the base's.
#[crate::probe::hit]
pub fn search_light_on_died(flags: &mut i32) -> bool {
    let old = *flags;
    *flags &= !ON;
    *flags != old
}

/// port: ReactiveTarget.IsRootEntity
#[crate::probe::hit]
pub fn reactive_target_is_root_entity() -> bool {
    true
}

/// port: ReactiveTarget.ConsumptionAmount
#[crate::probe::hit]
pub fn reactive_target_consumption_amount() -> i32 {
    1
}
