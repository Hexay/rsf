//! `MissionPoint` registry and query, `MissionObjective.IsObjectiveValid` (base). Breadth pass:
//! unwired.

use rsf_physics::Vec3;

use super::mission_instance_port::BlockedPoints;
use crate::math::unity;

/// A registered `MissionPoint`: its `Flags` and `transform.position`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MissionPoint {
    pub flags: i32,
    pub position: Vec3,
}

/// `MissionPoint.server_allMissionPoints` (a ListHashSet: insertion order), keyed by a point id.
#[derive(Debug, Clone, Default)]
pub struct MissionPoints(pub Vec<(u64, MissionPoint)>);

/// port: MissionPoint.OnEnable — registered once.
#[crate::probe::hit]
pub fn on_enable(all: &mut MissionPoints, id: u64, p: MissionPoint) {
    if !all.0.iter().any(|&(i, _)| i == id) {
        all.0.push((id, p));
    }
}

/// port: MissionPoint.OnDisable
#[crate::probe::hit]
pub fn on_disable(all: &mut MissionPoints, id: u64) {
    all.0.retain(|&(i, _)| i != id);
}

/// What `Start`/`DropToGround` schedule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DropStep {
    /// `InvokeHandler.Invoke(DropToGround, 0.5)`
    Retry,
    /// `transform.DropToGround()`
    Drop,
    Nothing,
}

/// port: MissionPoint.Start — a ground-dropped point drops 0.5 s later.
#[crate::probe::hit]
pub fn start(drop_to_ground: bool) -> DropStep {
    if drop_to_ground { DropStep::Retry } else { DropStep::Nothing }
}

/// port: MissionPoint.DropToGround — retried every 0.5 s while the game loads.
#[crate::probe::hit]
pub fn drop_to_ground(alive: bool, application_loading: bool) -> DropStep {
    match (alive, application_loading) {
        (false, _) => DropStep::Nothing,
        (true, true) => DropStep::Retry,
        (true, false) => DropStep::Drop,
    }
}

/// port: MissionPoint.TypeToIndex — TODO(exact): an unmapped flag throws KeyNotFoundException in vanilla.
#[crate::probe::hit]
pub fn type_to_index(id: i32) -> Option<i32> {
    Some(match id {
        1 => 0,
        2 => 1,
        4 => 2,
        8 => 3,
        128 => 7,
        256 => 8,
        512 => 9,
        1024 => 10,
        2048 => 11,
        4096 => 12,
        8192 => 13,
        _ => return None,
    })
}

/// port: MissionPoint.IndexToType
#[crate::probe::hit]
pub fn index_to_type(idx: i32) -> i32 {
    1i32.wrapping_shl(idx as u32)
}

/// port: MissionPoint.GetMissionPoints — points with every `flags` bit and none of
/// `exclusion_flags`, in (min, max] squared distance of `near`, at least 3 m from every blocked point.
#[crate::probe::hit]
pub fn get_mission_points(all: &MissionPoints, blocked: &BlockedPoints, points: &mut Vec<Vec3>, near: Vec3, (min_distance_sqr, max_distance_sqr): (f32, f32), flags: i32, exclusion_flags: i32) -> bool {
    let mut found = false;
    for &(_, p) in &all.0 {
        let (f, want, excl) = (p.flags as u32, flags as u32, exclusion_flags as u32);
        if f & want != want || (exclusion_flags != 0 && f & excl != 0) {
            continue;
        }
        let d = unity::sqr_magnitude(p.position - near);
        let in_band = d <= max_distance_sqr && d > min_distance_sqr;
        if !in_band {
            continue;
        }
        if blocked.0.values().any(|set| set.iter().any(|&b| unity::sqr_magnitude(b - p.position) < 9.0)) {
            continue;
        }
        points.push(p.position);
        found = true;
    }
    found
}

/// port: MissionObjective.IsObjectiveValid — the base objective is always valid (world-reading
/// overrides: truth/missions.rs `WORLD_OBJECTIVES`).
#[crate::probe::hit]
pub fn is_objective_valid(_index: i32) -> bool {
    true
}
