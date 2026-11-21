//! ServerInit / PostServerLoad / DoServerDestroy overrides of the graph's classes: each runs after
//! (ItemBasedFlowRestrictor: before) the base's, which is the host's (`io/spawn.rs`). Engine state
//! they touch (inventories, TOD, grids, child entities) goes through [`Env`].

use crate::env::Env;
use crate::graph::{BUSY, Io, ON, RESERVED1, Send};
use crate::kind::Kind;
use crate::trace::traced;
use crate::workq::Which;

/// `ElectricGenerator.ForcePuzzleReset` (an invoke; the PuzzleReset is the host's).
pub const FORCE_PUZZLE_RESET: &str = "ElectricGenerator.ForcePuzzleReset";

fn unbusy(io: &mut Io, id: u64) {
    io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(BUSY, false));
}

/// port: ElectricSwitch.ServerInit
pub fn switch_server_init(io: &mut Io, id: u64) {
    traced(io, "ElectricSwitch.ServerInit", Some(id), Vec::new, |io| unbusy(io, id))
}

/// port: SmartSwitch.ServerInit
pub fn smart_switch_server_init(io: &mut Io, id: u64) {
    traced(io, "SmartSwitch.ServerInit", Some(id), Vec::new, |io| unbusy(io, id))
}

/// port: PressButton.PostServerLoad
pub fn press_post_server_load(io: &mut Io, id: u64) {
    traced(io, "PressButton.PostServerLoad", Some(id), Vec::new, |io| {
        io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(ON, false))
    })
}

/// port: TimerSwitch.PostServerLoad — a timer saved mid-run restarts from zero.
pub fn timer_post_server_load(io: &mut Io, id: u64) {
    traced(io, "TimerSwitch.PostServerLoad", Some(id), Vec::new, |io| {
        let passed = match &io.n(id).kind {
            Kind::Timer(t) => t.time_passed,
            _ => return,
        };
        if passed == 0.0 {
            if io.n(id).is_on() {
                io.flags_scope(id, Some(Send::Update), |io| io.m(id).set(ON, false));
            }
        } else {
            crate::switches::timer_switch_pressed(io, id);
        }
    })
}

/// port: ElectricGenerator.ServerInit — `cachedPuzzleReset` is the host's; `enable_saving` = the
/// prefab's `enableSaving`.
pub fn generator_server_init(io: &mut Io, id: u64, enable_saving: bool) {
    traced(io, "ElectricGenerator.ServerInit", Some(id), Vec::new, |io| {
        if !enable_saving {
            io.invoke_in(id, FORCE_PUZZLE_RESET, 4.0);
        }
    })
}

/// port: ElectricGenerator.PostServerLoad
pub fn generator_post_server_load(io: &mut Io, id: u64) {
    traced(io, "ElectricGenerator.PostServerLoad", Some(id), Vec::new, |io| io.invoke_in(id, FORCE_PUZZLE_RESET, 4.0))
}

/// port: ElectricBattery.ServerInit — `lastDischargeCheck = 0` (a TimeSince: now).
pub fn battery_server_init(io: &mut Io, id: u64) {
    traced(io, "ElectricBattery.ServerInit", Some(id), Vec::new, |io| {
        let now = io.clock.time;
        if let Kind::Battery(b) = &mut io.m(id).kind {
            b.last_discharge_check = now;
        }
        io.work.get(Which::Discharge).add(id);
    })
}

/// port: ElectricBattery.DoServerDestroy
pub fn battery_do_server_destroy(io: &mut Io, id: u64) {
    traced(io, "ElectricBattery.DoServerDestroy", Some(id), Vec::new, |io| io.work.get(Which::Discharge).remove(id))
}

/// port: SolarPanel.DoServerDestroy
pub fn solar_do_server_destroy(io: &mut Io, id: u64) {
    traced(io, "SolarPanel.DoServerDestroy", Some(id), Vec::new, |io| io.work.get(Which::Solar).remove(id))
}

/// port: Elevator.PostServerLoad — Busy off, then the top floor's child entities (host).
pub fn elevator_post_server_load(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "Elevator.PostServerLoad", Some(id), Vec::new, |io| {
        unbusy(io, id);
        let top = io.n(id).has(RESERVED1);
        env.elevator_update_child_entities(id, top);
    })
}

/// port: CeilingLight.ServerInit
pub fn ceiling_light_server_init(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "CeilingLight.ServerInit", Some(id), Vec::new, |io| {
        let p = io.n(id).pos;
        env.farm_light_grid_add(id, p[0], p[2]);
    })
}

/// port: DigitalClock.ServerInit — `TOD_Time.OnMinute += OnMinute`.
pub fn clock_server_init(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "DigitalClock.ServerInit", Some(id), Vec::new, |_| env.subscribe_on_minute(id))
}

/// port: Telephone.ServerInit — `Controller.ServerInit()`, then `canAcceptItem += CanAcceptItem`.
pub fn telephone_server_init(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "Telephone.ServerInit", Some(id), Vec::new, |_| {
        env.phone_controller(id, PhoneLife::ServerInit);
        env.add_can_accept_item(id, "Telephone.CanAcceptItem");
    })
}

/// port: Telephone.PostServerLoad
pub fn telephone_post_server_load(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "Telephone.PostServerLoad", Some(id), Vec::new, |_| env.phone_controller(id, PhoneLife::PostServerLoad))
}

/// port: Fridge.ServerInit — `inventory.canAcceptItem = CanAcceptItem` (a set, not a combine).
pub fn fridge_server_init(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "Fridge.ServerInit", Some(id), Vec::new, |_| env.set_can_accept_item(id, "Fridge.CanAcceptItem"))
}

/// port: StorageMonitor.Init — the inventory's three item callbacks (after IOEntity.Init).
pub fn storage_monitor_init(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "StorageMonitor.Init", Some(id), Vec::new, |_| env.storage_monitor_subscribe(id))
}

/// port: IndustrialStorageAdaptor.ServerInit — `_cachedParent` and `cachedContainer` cleared.
pub fn adaptor_server_init(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "IndustrialStorageAdaptor.ServerInit", Some(id), Vec::new, |_| env.adaptor_clear_cache(id))
}

/// port: CCTV_RC.PostServerLoad — `UpdateRotation(10000)`: the aim snaps to its target.
pub fn cctv_post_server_load(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "CCTV_RC.PostServerLoad", Some(id), Vec::new, |_| env.cctv_update_rotation(id, 10000.0))
}

/// port: CCTV_RC.DoServerDestroy — `skip_move_update`: `rcControls == None`.
pub fn cctv_do_server_destroy(io: &mut Io, env: &mut dyn Env, id: u64, skip_move_update: bool) {
    traced(io, "CCTV_RC.DoServerDestroy", Some(id), Vec::new, |_| {
        if !skip_move_update {
            env.cctv_work_queue_remove(id);
        }
    })
}

/// port: ItemBasedFlowRestrictor.ServerInit — before the base's: a missing inventory is made
/// (`CreateInventory(true)`, `OnInventoryFirstCreated`: host), the decay and destroy invokes,
/// `RefreshCurrentPassthroughItemId` (host).
pub fn restrictor_server_init(io: &mut Io, env: &mut dyn Env, id: u64, has_inventory: bool) {
    traced(io, "ItemBasedFlowRestrictor.ServerInit", Some(id), Vec::new, |io| {
        if !has_inventory {
            env.create_default_inventory(id);
        }
        crate::tick::restrictor_server_init(io, id);
        env.refresh_current_passthrough_item_id(id);
    })
}

/// port: IndustrialCrafter.ServerInit — after the base's.
pub fn crafter_server_init(io: &mut Io, env: &mut dyn Env, id: u64) {
    traced(io, "IndustrialCrafter.ServerInit", Some(id), Vec::new, |_| crate::entities::crafter_create_inventory(env, id, true))
}

/// port: WaterPurifier.ServerInit — a fresh purifier spawns its storage (a save brings its own).
pub fn purifier_server_init(io: &mut Io, env: &mut dyn Env, id: u64, loading_save: bool) {
    traced(io, "WaterPurifier.ServerInit", Some(id), Vec::new, |io| {
        if !loading_save {
            crate::entities::purifier_spawn_storage_ent(io, env, id, false);
        }
    })
}

/// port: Hopper.ServerInit — `queueScanAction` is the invoke key ([`crate::hopper::QUEUE_SCAN`]).
/// Gotcha: vanilla's OnFlagsChanged also scans while `DebugMode`; the only Hopper prefab has it
/// false (truth entities.json), so `hopper::on_flags_changed` leaves it out.
pub fn hopper_server_init(io: &mut Io, id: u64, debug_mode: bool) {
    traced(io, "Hopper.ServerInit", Some(id), Vec::new, |io| {
        if debug_mode {
            let f = io.n(id).flags;
            crate::hopper::on_flags_changed(io, id, f);
        }
    })
}

/// `PhoneController.WatchForDisconnects`, a repeating invoke on the Telephone (host's method).
pub const WATCH_FOR_DISCONNECTS: &str = "PhoneController.WatchForDisconnects";

/// port: Telephone.OnFlagsChanged — after the base's: a powered-phone call drops when Busy
/// without power; Busy starts or stops the disconnect watch; then the controller's own (host).
pub fn telephone_on_flags_changed(io: &mut Io, env: &mut dyn Env, id: u64, old: i32, require_power: bool) {
    traced(io, "Telephone.OnFlagsChanged", Some(id), Vec::new, |io| {
        let next = io.n(id).flags;
        if require_power && next & BUSY != 0 && next & crate::graph::RESERVED8 == 0 {
            env.phone_hang_up(id);
        }
        if (old & BUSY != 0) != (next & BUSY != 0) {
            if next & BUSY != 0 {
                if !io.is_invoking(id, WATCH_FOR_DISCONNECTS) {
                    io.invoke_repeating(id, WATCH_FOR_DISCONNECTS, 0.0, 0.1);
                }
            } else {
                io.cancel_invoke(id, WATCH_FOR_DISCONNECTS);
            }
        }
        env.phone_controller_on_flags_changed(id, old, next);
    })
}

/// The `PhoneController` life call a Telephone forwards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhoneLife {
    ServerInit,
    PostServerLoad,
}
