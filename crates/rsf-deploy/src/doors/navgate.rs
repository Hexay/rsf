//! A door's Gen2 nav gate (`Door.InitializeNavGate`): the aperture its moving colliders span with
//! the leaves posed closed, and the slabs each open pose's leaves rest in, measured by driving the
//! animator to the end of each clip. One measure per prefab is cached (`navGateCacheByPrefab`).
//! The init itself: [`super::navgate_init`].

use std::collections::HashSet;

use super::bounds::{Bounds, Mat4};
use super::colliders::{Collider, measure_leaf_rest_slabs};
use crate::env::Env;

/// `Door.NavGateLeafBoneNames`
pub const LEAF_BONE_NAMES: [&str; 7] = ["hinge_L", "hinge_R", "hatch_L", "hatch_R", "gate_l", "gate_r", "gate_lock"];

/// `BaseEntity.Flags.Reserved1`: the door opened the reverse way.
pub const RESERVED1: i32 = 0x100;

/// The prefab fields the nav gate reads.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GateDef {
    pub prefab_id: u32,
    pub short_name: String,
    pub can_reverse_open: bool,
    /// `AllowNavGate` (the subclass's override).
    pub allow_nav_gate: bool,
}

/// `Door.navGate*`
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NavGate {
    pub is_gate: bool,
    pub moving_colliders: Option<HashSet<u64>>,
    /// Transform handles.
    pub swing_roots: Option<Vec<u64>>,
    pub leaf_rest_slabs: Option<Vec<Bounds>>,
    pub leaf_reverse_slab_start: i32,
    pub aperture_local: Bounds,
    pub aperture_raw_local: Bounds,
    pub leaf_region_local: Bounds,
}

/// `Door.NavGateCacheEntry`
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CacheEntry {
    pub is_gate: bool,
    pub leaf_rest_slabs: Option<Vec<Bounds>>,
    pub leaf_reverse_slab_start: i32,
    pub leaf_region_local: Bounds,
}

/// What the nav-gate measure asks the engine. Transforms are handles; `door` is the door's net id.
pub trait NavGateEnv: Env {
    /// `AI.useUnityNavmesh`
    fn use_unity_navmesh(&mut self) -> bool;
    /// `RustNavDoorGates.gatesEnabled`
    fn gates_enabled(&mut self) -> bool;
    /// `RustNav.enableVerboseLogs`
    fn verbose_logs(&mut self) -> bool {
        false
    }
    fn log(&mut self, _msg: &str) {}
    fn cache_get(&mut self, prefab: u32) -> Option<CacheEntry>;
    fn cache_set(&mut self, prefab: u32, e: CacheEntry);
    /// `transform.GetComponentsInChildren<Transform>(true)`: (handle, name), self first.
    fn transforms_in_children(&mut self, door: u64) -> Vec<(u64, String)>;
    /// `model.rootBone` when it isn't the door's own transform (none: no model or bone).
    fn model_root_bone(&mut self, door: u64) -> Option<u64>;
    /// `BusyColliderRoots` / `ClosedColliderRoots`' live entries.
    fn busy_collider_roots(&mut self, door: u64) -> Vec<u64>;
    fn closed_collider_roots(&mut self, door: u64) -> Vec<u64>;
    /// `root.GetComponentsInChildren<Collider>(true)` as posed now (none: a destroyed root).
    fn colliders(&mut self, root: u64) -> Option<Vec<Collider>>;
    /// `transform.worldToLocalMatrix`
    fn world_to_local(&mut self, door: u64) -> Mat4;
    /// `Door.RefreshNavAperture` (`navGateApertureLocal` from the raw aperture).
    fn refresh_nav_aperture(&mut self, g: &mut NavGate);
    /// `model.animator` exists and `isInitialized`.
    fn animator_initialized(&mut self, door: u64) -> bool;
    fn animator_enabled(&mut self, door: u64) -> bool;
    fn set_animator_enabled(&mut self, door: u64, on: bool);
    fn animator_fire_events(&mut self, door: u64) -> bool;
    fn set_animator_fire_events(&mut self, door: u64, on: bool);
    fn animator_active_and_enabled(&mut self, door: u64) -> bool;
    /// `animator.SetBool(Animator.StringToHash(name), v)`
    fn animator_set_bool(&mut self, door: u64, name: &'static str, v: bool);
    /// `animator.Update(dt)`
    fn animator_update(&mut self, door: u64, dt: f32);
}

/// port: Door.get_IsNavGate
pub fn is_nav_gate(env: &mut dyn NavGateEnv, g: &NavGate) -> bool {
    g.is_gate && env.gates_enabled()
}

/// `animator.Update(0); animator.Update(20)`: a clip run to its end.
fn settle(env: &mut dyn NavGateEnv, door: u64) {
    env.animator_update(door, 0.0);
    env.animator_update(door, 20.0);
}

/// port: Door.SnapLeavesClosedForMeasure — the closed pose, events off; `flags` = the door's.
pub fn snap_leaves_closed_for_measure(env: &mut dyn NavGateEnv, door: u64, def: &GateDef, flags: i32) {
    if !env.animator_initialized(door) {
        return;
    }
    let (enabled, events) = (env.animator_enabled(door), env.animator_fire_events(door));
    env.set_animator_fire_events(door, false);
    env.set_animator_enabled(door, true);
    if env.animator_active_and_enabled(door) {
        env.animator_set_bool(door, "open", false);
        if def.can_reverse_open {
            env.animator_set_bool(door, "reverseOpen", false);
        }
        settle(env, door);
        if def.can_reverse_open {
            env.animator_set_bool(door, "reverseOpen", flags & RESERVED1 != 0);
        }
    }
    env.set_animator_enabled(door, enabled);
    env.set_animator_fire_events(door, events);
}

fn measure(env: &mut dyn NavGateEnv, door: u64, g: &mut NavGate) {
    let roots: Vec<_> = g.swing_roots.clone().unwrap_or_default().into_iter().map(|r| env.colliders(r)).collect();
    let w2l = env.world_to_local(door);
    measure_leaf_rest_slabs(&roots, &w2l, g.leaf_rest_slabs.get_or_insert_with(Vec::new));
}

/// port: Door.CaptureLeafRestSlabs — the forward open pose's slabs, then the reverse one's
/// (from `leaf_reverse_slab_start`), then closed again.
pub fn capture_leaf_rest_slabs(env: &mut dyn NavGateEnv, door: u64, def: &GateDef, flags: i32, g: &mut NavGate) {
    if !env.animator_initialized(door) {
        return;
    }
    let (enabled, events) = (env.animator_enabled(door), env.animator_fire_events(door));
    env.set_animator_fire_events(door, false);
    env.set_animator_enabled(door, true);
    if !env.animator_active_and_enabled(door) {
        env.set_animator_enabled(door, enabled);
        env.set_animator_fire_events(door, events);
        return;
    }
    g.leaf_rest_slabs = Some(Vec::new());
    env.animator_set_bool(door, "open", true);
    if def.can_reverse_open {
        env.animator_set_bool(door, "reverseOpen", false);
    }
    settle(env, door);
    measure(env, door, g);
    g.leaf_reverse_slab_start = g.leaf_rest_slabs.as_ref().map_or(0, |s| s.len() as i32);
    if def.can_reverse_open {
        env.animator_set_bool(door, "open", false);
        settle(env, door);
        env.animator_set_bool(door, "reverseOpen", true);
        env.animator_set_bool(door, "open", true);
        settle(env, door);
        measure(env, door, g);
        env.animator_set_bool(door, "reverseOpen", flags & RESERVED1 != 0);
    }
    env.animator_set_bool(door, "open", false);
    settle(env, door);
    env.set_animator_enabled(door, enabled);
    env.set_animator_fire_events(door, events);
}
