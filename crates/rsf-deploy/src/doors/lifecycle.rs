//! A door's engine-side lifecycle pieces: its push boxes' activation, the animator put to sleep,
//! the reverse-open parameter, leaving the Gen2 door registry, its NPC trigger box, the nav link
//! it picks, and the room-occlusion repartition an opened portal triggers.

use super::navgate::RESERVED1;
use crate::env::{Env, traced};

/// `AnimatedBuildingBlock.Flags.Busy`
const BUSY: i32 = 0x2000;

/// `RustNavDoorGates.DoorEntry` as Unregister reads it.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GateEntry {
    pub grid_position: [f32; 3],
}

/// What `PutAnimatorToSleep` asks the engine.
pub trait AnimatorEnv: Env {
    /// The model and its animator exist.
    fn has_animator(&mut self, door: u64) -> bool;
    /// `Debug.LogWarning(msg)`
    fn log_warning(&mut self, _msg: &str) {}
    /// `transform.GetRecursiveName()`
    fn recursive_name(&mut self, door: u64) -> String;
    fn set_animator_enabled(&mut self, door: u64, on: bool);
    /// `OnFlagsChanged(old, flags)` + `SendNetworkUpdate` (a `SendNetworkUpdate` scope's end).
    fn flags_changed(&mut self, door: u64, old: i32, flags: i32);
    /// `OnAnimatorDisabled()` (the subclass's override).
    fn on_animator_disabled(&mut self, door: u64);
}

/// `RustNavDoorGates`' registry as `Unregister` / `Apply` use it.
pub trait GatesEnv: Env {
    /// `RustNavDoorGates.allDoors.Remove(door, out entry)`.
    fn gates_remove(&mut self, door: u64) -> Option<GateEntry>;
    /// `RustNavDoorGates.doorGrid.Remove(pos, door)`.
    fn gate_grid_remove(&mut self, pos: [f32; 3], door: u64);
    /// `RustNavDoorGates.RemoveFromNeighbourLists(door, entry)`.
    fn remove_from_neighbour_lists(&mut self, door: u64, e: &GateEntry);
    /// `Rust.Application.isLoadingSave`
    fn is_loading_save(&mut self) -> bool;
    /// `RustNavDoorGates.ApplyDoors([door], topologyChanged)`.
    fn apply_doors(&mut self, doors: &[u64], topology_changed: bool);
}

pub trait DoorLifeEnv: AnimatorEnv + GatesEnv {
    /// `vehiclePhysBoxes`' live entries (none: the array is null).
    fn vehicle_phys_boxes(&mut self, door: u64) -> Option<Vec<u64>>;
    /// `triggerNotify.enabled = on; gameObject.SetActive(on)`.
    fn set_push_box(&mut self, push_box: u64, on: bool);
    /// `animator.SetBool(Animator.StringToHash(name), v)`
    fn animator_set_bool(&mut self, door: u64, name: &'static str, v: bool);
    /// `DecayEntity.DoServerDestroy` (the base chain).
    fn base_do_server_destroy(&mut self, door: u64);
    /// NPCDoorTriggerBox.Setup's engine part: parented under the door (local), layer 18, a trigger
    /// `BoxCollider` (center 0, side `size`), added to `AllDoors` at its position.
    fn setup_npc_trigger_box(&mut self, trigger: u64, door: u64, layer: i32, size: f32);
    /// `ConVar.AI.npc_door_trigger_size`
    fn npc_door_trigger_size(&mut self) -> f32 {
        1.5
    }
}

/// port: Door.ToggleVehiclePushBoxes
pub fn toggle_vehicle_push_boxes(env: &mut dyn DoorLifeEnv, door: u64, on: bool) {
    let Some(boxes) = env.vehicle_phys_boxes(door) else { return };
    for b in boxes {
        env.set_push_box(b, on);
    }
}

/// port: AnimatedBuildingBlock.PutAnimatorToSleep — the animator off, `Busy` cleared; `flags`
/// is the door's.
pub fn put_animator_to_sleep(env: &mut dyn AnimatorEnv, door: u64, flags: &mut i32) {
    traced(env, "AnimatedBuildingBlock.PutAnimatorToSleep", door, &[], |env| {
        if !env.has_animator(door) {
            let name = env.recursive_name(door);
            env.log_warning(&format!("{name} has missing model/animator"));
            return;
        }
        env.set_animator_enabled(door, false);
        let old = *flags;
        *flags &= !BUSY;
        if *flags != old {
            env.flags_changed(door, old, *flags);
        }
        env.on_animator_disabled(door);
    })
}

/// port: Door.ApplySubAnimationParameters — `reverseOpen` follows Reserved1 on a reversible door.
pub fn apply_sub_animation_parameters(env: &mut dyn DoorLifeEnv, door: u64, can_reverse_open: bool, flags: i32) {
    if can_reverse_open {
        env.animator_set_bool(door, "reverseOpen", flags & RESERVED1 != 0);
    }
}

/// port: Rust.Ai.Gen2.Nav.RustNavDoorGates.Unregister
pub fn gates_unregister(env: &mut dyn GatesEnv, door: u64) {
    crate::env::mark("Rust.Ai.Gen2.Nav.RustNavDoorGates.Unregister");
    if let Some(e) = env.gates_remove(door) {
        env.gate_grid_remove(e.grid_position, door);
        env.remove_from_neighbour_lists(door, &e);
    }
}

/// port: Rust.Ai.Gen2.Nav.RustNavDoorGates.Apply(Door,Boolean)
pub fn gates_apply(env: &mut dyn GatesEnv, door: u64, topology_changed: bool) {
    if env.is_loading_save() {
        return;
    }
    env.apply_doors(&[door], topology_changed);
}

/// port: Door.DoServerDestroy
pub fn do_server_destroy(env: &mut dyn DoorLifeEnv, door: u64) {
    traced(env, "Door.DoServerDestroy", door, &[], |env| {
        gates_unregister(env, door);
        env.base_do_server_destroy(door);
    })
}

/// `LayerMask` 18 ("Trigger").
pub const TRIGGER_LAYER: i32 = 18;

/// port: NPCDoorTriggerBox.Setup
pub fn npc_trigger_box_setup(env: &mut dyn DoorLifeEnv, trigger: u64, door: u64) {
    let size = env.npc_door_trigger_size();
    env.setup_npc_trigger_box(trigger, door, TRIGGER_LAYER, size);
}

/// port: AIInformationZone.GetClosestNavMeshLink — the first link nearer than every earlier one,
/// stopping at one within 0.25; `links` = (id, position) in `navMeshLinks` order.
pub fn get_closest_nav_mesh_link(links: &[(u64, [f32; 3])], pos: [f32; 3]) -> Option<u64> {
    let mut best = None;
    let mut dist = f32::INFINITY;
    for &(id, p) in links {
        // TODO(exact): Vector3.Distance's Mono evaluation width (f32 here).
        let (dx, dy, dz) = (p[0] - pos[0], p[1] - pos[1], p[2] - pos[2]);
        let d = (dx * dx + dy * dy + dz * dz).sqrt();
        if d < dist {
            best = Some(id);
            dist = d;
            if d < 0.25 {
                break;
            }
        }
    }
    best
}

/// The statics `RoomOcclusionManager.OnPortalOpened` gates on.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Occlusion {
    pub partition_active: bool,
    /// `RoomOcclusion.occlusion`
    pub occlusion: i32,
    /// `RoomOcclusion.occlusion_door_immediate`
    pub door_immediate: bool,
    pub portal_state_version: i32,
    pub visibility_portal_version: i32,
    /// `RoomOcclusionDelivery.InCycle`
    pub in_cycle: bool,
}

pub trait OcclusionEnv: Env {
    /// `RoomOcclusionManager.Repartition()`
    fn repartition(&mut self);
    /// `RoomOcclusionDelivery.RefreshForOpenedPortal(portal)`
    fn refresh_for_opened_portal(&mut self, portal: u64);
}

/// port: RoomOcclusionManager.OnPortalOpened — an immediate repartition when the partition is
/// maintained and stale (the profiler timer is dropped).
pub fn on_portal_opened(env: &mut dyn OcclusionEnv, o: &Occlusion, portal: u64) {
    if o.partition_active && o.occlusion != 0 && o.door_immediate && o.portal_state_version != o.visibility_portal_version && !o.in_cycle {
        env.repartition();
        env.refresh_for_opened_portal(portal);
    }
}
