//! Vine swinging: `VineSwingingTree`, `VineLaunchPoint`, `VineUtils` and `VineMountable`'s grid,
//! init and load (VineSwingingTree.cs, VineLaunchPoint.cs, VineUtils.cs, VineMountable.cs:14-125,
//! 237-300, 519-700). Breadth pass: unwired; a launch point is (tree net id, index), physics
//! line-of-sight tests are closures.

use rsf_ai::math::remap_clamped;
use rsf_ai::spatial::Grid;
use rsf_physics::{Vec3, v3};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{VineDestination, VineMountable as ProtoVineMountable, VineTree};

use crate::base::flags::RESERVED1;
use crate::math::mathf::lerp_exact;
use crate::math::unity::{add_v, angle_axis, angle_v, cross_v, distance_v, div_v, normalized_v, rotate, scale_v, sub_v};

/// A launch point: its tree and index in `ParentTree.LaunchPoints`.
pub type PointKey = (u64, i32);

/// `VineLaunchPoint.pointGrid` and `VineMountable.pointGrid` (both `Grid<T>()`: 32 m cells).
pub struct VineGrids {
    pub launch_points: Grid<PointKey>,
    pub mountables: Grid<u64>,
}

impl Default for VineGrids {
    fn default() -> Self {
        Self { launch_points: Grid::new(32, 8096.0), mountables: Grid::new(32, 8096.0) }
    }
}

/// port: VineMountable.get_pointGrid
#[crate::probe::hit]
pub fn mountable_point_grid(g: &VineGrids) -> &Grid<u64> {
    &g.mountables
}

/// port: VineUtils.SampleParabola
#[crate::probe::hit]
pub fn sample_parabola(start: Vec3, end: Vec3, height: f32, t: f32, use_level_direction: bool) -> Vec3 {
    let num = (f64::from(t) * 2.0 - 1.0) as f32;
    let k = ((f64::from(0.0f32 - num) * f64::from(num) + 1.0) * f64::from(height)) as f32;
    if (start.y - end.y).abs() < 0.1 {
        let vector = sub_v(end, start);
        let mut result = add_v(start, scale_v(vector, t));
        result.y = (f64::from(result.y) + (f64::from(0.0f32 - num) * f64::from(num) + 1.0) * f64::from(height)) as f32;
        return result;
    }
    let vector2 = sub_v(end, start);
    let rhs = sub_v(end, v3(start.x, end.y, start.z));
    let lhs = cross_v(vector2, rhs);
    let mut vector3 = if use_level_direction { cross_v(lhs, rhs) } else { cross_v(lhs, vector2) };
    if end.y > start.y {
        vector3 = v3(-vector3.x, -vector3.y, -vector3.z);
    }
    add_v(add_v(start, scale_v(vector2, t)), scale_v(normalized_v(vector3), k))
}

/// port: VineUtils.RotateAroundWorldAxis
#[crate::probe::hit]
pub fn rotate_around_world_axis(point: Vec3, pivot: Vec3, axis: Vec3, angle: f32) -> Vec3 {
    let q = angle_axis(angle, axis);
    add_v(pivot, rotate(q, sub_v(point, pivot)))
}

/// `VineLaunchPoint`'s prefab fields and world transform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LaunchPoint {
    pub key: PointKey,
    pub position: Vec3,
    pub forward: Vec3,
    pub maximum_destination_range: f32,
    pub minimum_destination_range: f32,
    pub max_distance_height: f32,
    pub min_distance_height: f32,
    pub angle: f32,
    pub vine_spawn_offset: f32,
    pub use_level_direction: bool,
    pub has_died: bool,
}

/// port: VineLaunchPoint.Index — this point's slot in its tree's `LaunchPoints` (-1: no tree / absent).
#[crate::probe::hit]
pub fn index(tree_points: Option<&[PointKey]>, this: PointKey) -> i32 {
    tree_points.and_then(|p| p.iter().position(|&k| k == this)).map_or(-1, |i| i as i32)
}

/// port: VineLaunchPoint.GetSwingPointAtTime(System.Single,UnityEngine.Vector3)
#[crate::probe::hit]
pub fn get_swing_point_at_time(p: &LaunchPoint, time: f32, for_point: Vec3) -> Vec3 {
    let mut position = p.position;
    let mut vector = for_point;
    let normalized = normalized_v(sub_v(vector, position));
    position = add_v(position, scale_v(normalized, p.vine_spawn_offset));
    vector = add_v(vector, scale_v(normalized, 0.0 - p.vine_spawn_offset));
    let t = remap_clamped(distance_v(position, vector), p.minimum_destination_range, p.maximum_destination_range, 0.0, 1.0);
    let point = sample_parabola(position, vector, lerp_exact(p.min_distance_height, p.max_distance_height, t), time, p.use_level_direction);
    let pivot = div_v(add_v(position, vector), 2.0);
    rotate_around_world_axis(point, pivot, normalized_v(sub_v(position, vector)), p.angle)
}

/// port: VineLaunchPoint.GetSwingPointAtTime(System.Single,VineLaunchPoint)
#[crate::probe::hit]
pub fn get_swing_point_at_time_to(p: &LaunchPoint, time: f32, for_point: &LaunchPoint) -> Vec3 {
    get_swing_point_at_time(p, time, for_point.position)
}

/// port: VineLaunchPoint.ServerInit
#[crate::probe::hit]
pub fn launch_point_server_init(p: &mut LaunchPoint, g: &mut VineGrids) {
    g.launch_points.add(p.key, p.position.x, p.position.z);
    p.has_died = false;
}

/// port: VineLaunchPoint.DoServerDestroy — once; true = `VineMountable.NotifyVinesLaunchSiteRemoved(this)` follows.
#[crate::probe::hit]
pub fn launch_point_do_server_destroy(p: &mut LaunchPoint, g: &mut VineGrids) -> bool {
    if p.has_died {
        return false;
    }
    p.has_died = true;
    g.launch_points.remove(&p.key);
    true
}

/// port: VineLaunchPoint.GetReceivePoints — `lookup` resolves a grid key to its point, `los(a, b)` =
/// `GamePhysics.LineOfSightRadius(a, b, 1084293377, 0.25, ParentTree)`. A blocked candidate ends
/// the scan with false (points found so far stay in `points`).
#[crate::probe::hit]
pub fn get_receive_points(
    p: &LaunchPoint,
    g: &VineGrids,
    lookup: impl Fn(PointKey) -> Option<LaunchPoint>,
    los: impl Fn(Vec3, Vec3) -> bool,
    points: &mut Vec<PointKey>,
) -> bool {
    let position = p.position;
    let forward = p.forward;
    let mut result = false;
    let mut found = Vec::new();
    g.launch_points.query(position.x, position.z, p.maximum_destination_range, &mut found);
    for key in found {
        if key == p.key || points.contains(&key) {
            continue;
        }
        let Some(item) = lookup(key) else { continue };
        let position2 = item.position;
        let level = v3(position2.x, position.y, position2.z);
        let num = distance_v(position, level);
        let back = v3(-item.forward.x, -item.forward.y, -item.forward.z);
        if num > p.maximum_destination_range
            || num < p.minimum_destination_range
            || angle_v(forward, normalized_v(sub_v(level, position))) > 45.0
            || angle_v(forward, back) > 90.0
        {
            continue;
        }
        if !los(position, position2) {
            return false;
        }
        let swing = get_swing_point_at_time(p, 0.5, position2);
        if !los(position, swing) || !los(position2, swing) {
            return false;
        }
        points.push(key);
        result = true;
    }
    result
}

/// `VineSwingingTree`'s server fields.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VineTreeState {
    /// `SpawnedVines` uids (0 = unset).
    pub spawned_vines: Vec<u64>,
    pub launch_points: Vec<PointKey>,
}

/// port: VineSwingingTree.get_IncludeInNavmesh
#[crate::probe::hit]
pub fn include_in_navmesh() -> bool {
    true
}

/// port: VineSwingingTree.EnsureVineArrayLength
#[crate::probe::hit]
pub fn ensure_vine_array_length(t: &mut VineTreeState, index: i32) {
    while t.spawned_vines.len() as i64 <= i64::from(index) {
        t.spawned_vines.push(0);
    }
}

/// port: VineSwingingTree.GetSpawnedVine — the uid at the point's index (an index of -1 throws:
/// TODO(exact) — None here).
#[crate::probe::hit]
pub fn get_spawned_vine(t: &mut VineTreeState, point_index: i32) -> Option<u64> {
    ensure_vine_array_length(t, point_index);
    let i = usize::try_from(point_index).ok()?;
    t.spawned_vines.get(i).copied().filter(|&u| u != 0)
}

/// port: VineSwingingTree.SetSpawnedVine
#[crate::probe::hit]
pub fn set_spawned_vine(t: &mut VineTreeState, point_index: i32, vine: Option<u64>) {
    ensure_vine_array_length(t, point_index);
    if let Ok(i) = usize::try_from(point_index) {
        t.spawned_vines[i] = vine.unwrap_or(0);
    }
}

/// port: VineLaunchPoint.get_spawnedVine
#[crate::probe::hit]
pub fn launch_point_spawned_vine(t: &mut VineTreeState, point_index: i32) -> Option<u64> {
    get_spawned_vine(t, point_index)
}

/// port: VineSwingingTree.GetVineSpawnPos — `destinations` = the receive points' positions.
#[crate::probe::hit]
pub fn get_vine_spawn_pos(destinations: &[Vec3], tree_pos: Vec3, tree_up: Vec3, height: f32, radius: f32) -> Vec3 {
    if destinations.is_empty() {
        return Vec3::ZERO;
    }
    let mut zero = Vec3::ZERO;
    for &d in destinations {
        zero = add_v(zero, d);
    }
    zero = div_v(zero, destinations.len() as f32);
    let vector = add_v(tree_pos, scale_v(tree_up, height));
    zero.y = vector.y;
    let n = normalized_v(sub_v(zero, vector));
    add_v(vector, scale_v(n, radius))
}

/// What `RefreshVineState` does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshVine {
    /// `Invoke(RefreshVineState, 0.25)` (the world is still loading).
    Retry,
    /// `SpawnVineIfPossible(this)` on each point, in order.
    SpawnAll(Vec<PointKey>),
}

/// port: VineSwingingTree.RefreshVineState — `loading` = `Rust.Application.isLoading`.
#[crate::probe::hit]
pub fn refresh_vine_state(t: &VineTreeState, loading: bool) -> RefreshVine {
    if loading { RefreshVine::Retry } else { RefreshVine::SpawnAll(t.launch_points.clone()) }
}

/// port: VineSwingingTree.ServerInit — after `TreeEntity.ServerInit`: every point's `ServerInit`,
/// then `Invoke(RefreshVineState, 0.25)` (the returned delay).
#[crate::probe::hit]
pub fn tree_server_init(points: &mut [LaunchPoint], g: &mut VineGrids) -> f32 {
    for p in points.iter_mut() {
        launch_point_server_init(p, g);
    }
    0.25
}

/// port: VineSwingingTree.Save
#[crate::probe::hit]
pub fn tree_save(t: &VineTreeState) -> VineTree {
    VineTree { spawned_vines: t.spawned_vines.iter().map(|&u| NetworkableId(u)).collect() }
}

/// port: VineSwingingTree.Load
#[crate::probe::hit]
pub fn tree_load(t: &mut VineTreeState, msg: Option<&VineTree>) {
    if let Some(m) = msg {
        t.spawned_vines = m.spawned_vines.iter().map(|n| n.0).collect();
    }
}

/// What `SpawnVineIfPossible` decided.
#[derive(Debug, Clone, PartialEq)]
pub enum SpawnVine {
    /// The existing vine re-`Initialise`d with these destinations at its anchor, then updated.
    Reinitialise { vine: u64, points: Vec<PointKey> },
    Nothing,
    /// Create `VineMountablePrefab` at `at` (or the vacant arrival point), store it as this point's
    /// vine, `Initialise(this, points, spawn_pos)`, spawn, update.
    Create { at: Vec3, points: Vec<PointKey> },
}

/// port: VineLaunchPoint.SpawnVineIfPossible — `existing` = `spawnedVine`; `receive` runs
/// [`get_receive_points`] into the list; `away_vines_near` = for each `VineMountable` in the 5 m
/// overlap of the spawn point, whether it has `Reserved1` (Away); `spawn_at` =
/// `transform.TransformPoint(forward * VineSpawnOffset)`.
#[crate::probe::hit]
pub fn spawn_vine_if_possible(
    p: &mut LaunchPoint,
    existing: Option<u64>,
    mut receive: impl FnMut(&mut Vec<PointKey>) -> bool,
    away_vines_near: &[bool],
    spawn_at: Vec3,
) -> SpawnVine {
    p.has_died = false;
    let mut points = Vec::new();
    if let Some(vine) = existing {
        return if receive(&mut points) { SpawnVine::Reinitialise { vine, points } } else { SpawnVine::Nothing };
    }
    receive(&mut points);
    if points.is_empty() || away_vines_near.iter().any(|&away| !away) {
        return SpawnVine::Nothing;
    }
    SpawnVine::Create { at: spawn_at, points }
}

/// `VineMountable.VinePoint`: tree uid and launch point index.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct VinePoint {
    pub tree: u64,
    pub point_index: i32,
}

/// `VineMountable`'s loaded fields.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VineMountableState {
    pub flags: i32,
    pub world_space_anchor_point: Vec3,
    pub origin: VinePoint,
    pub current_location: VinePoint,
    pub destinations: Vec<VinePoint>,
}

/// port: VineMountable+VinePoint.Load
#[crate::probe::hit]
pub fn vine_point_load(d: &VineDestination) -> VinePoint {
    VinePoint { tree: d.target_tree.0, point_index: d.index }
}

/// port: VineMountable+VinePoint.Save
#[crate::probe::hit]
pub fn vine_point_save(p: &VinePoint) -> VineDestination {
    VineDestination { target_tree: NetworkableId(p.tree), index: p.point_index }
}

/// port: VineMountable.ServerInit — after `BaseMountable.ServerInit`.
#[crate::probe::hit]
pub fn mountable_server_init(g: &mut VineGrids, vine: u64, pos: Vec3) {
    g.mountables.add(vine, pos.x, pos.z);
}

/// port: VineMountable.PostServerLoad — back at its origin point (`origin_pos`: None when it no
/// longer resolves), no longer Away. Returns the new position and whether the flags changed.
#[crate::probe::hit]
pub fn mountable_post_server_load(s: &mut VineMountableState, origin_pos: Option<Vec3>) -> Option<(Vec3, bool)> {
    let pos = origin_pos?;
    let old = s.flags;
    s.flags &= !RESERVED1;
    Some((pos, s.flags != old))
}

/// port: VineMountable.Load
#[crate::probe::hit]
pub fn mountable_load(s: &mut VineMountableState, msg: Option<&ProtoVineMountable>) {
    let Some(m) = msg else { return };
    s.world_space_anchor_point = v3(m.anchor_point.x, m.anchor_point.y, m.anchor_point.z);
    if let Some(o) = m.origin_point.as_deref() {
        s.origin = vine_point_load(o);
    }
    if let Some(c) = m.current_location.as_deref() {
        s.current_location = vine_point_load(c);
    }
    s.destinations = m.destinations.iter().map(vine_point_load).collect();
}
