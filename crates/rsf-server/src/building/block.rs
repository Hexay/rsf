//! The state a placed construction carries: `Placed` (every construction: its definition, flags,
//! owner, the demolish/rotate windows), `Block` (`BuildingBlock`: grade, skin, model state),
//! `Decay` (`DecayEntity`: building id, time placed), and their network form.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{DecayEntity as ProtoDecay, Entity as ProtoEntity, Workbench as ProtoWorkbench};

use super::defs::Construction;
use super::wallpaper::Paper;
use crate::entity::NetworkDirty;
use crate::entity::net_cached::with_query;
use crate::sim::SimTime;

/// `BaseEntity.Flags` placement sets.
pub mod flags {
    /// `BuildingBlock.BlockFlags.CanRotate` (`Reserved1`).
    pub const CAN_ROTATE: i32 = 0x80;
    /// `DecayEntity.DemolishFlag` (`Reserved2`).
    pub const DEMOLISH: i32 = 0x100;
}

/// `BuildingBlock.StartBeingRotatable`'s 600 s (the demolish window is
/// `decayentity.demolish_seconds`).
pub const ROTATE_SECONDS: f32 = 600.0;

/// Any entity built through `Planner.DoBuild`.
#[derive(Component, Debug, Clone)]
pub struct Placed {
    pub construction: Arc<Construction>,
    /// `BaseEntity.flags` (the network form's `baseEntity.flags`).
    pub flags: i32,
    /// `OwnerID`.
    pub owner: u64,
    /// `skinID`.
    pub skin: u64,
    /// When `StopBeingDemolishable` / `StopBeingRotatable` run (`Invoke`), sim seconds.
    pub stop_demolishable_at: Option<f32>,
    pub stop_rotatable_at: Option<f32>,
    pub boat: BoatState,
}

/// Unsaved state of a boat building station, a steering wheel and a small engine, here because a component of its own reorders queries.
#[derive(Debug, Clone, Copy, Default)]
pub struct BoatState {
    /// `BoatBuildingStation.cachedSteeringWheel`
    pub cached_wheel: Option<Entity>,
    /// `BoatBuildingStation.KilledDuringWheelFinish`
    pub killed_during_wheel_finish: bool,
    /// `BoatBuildingStation.autoClosePassCount`
    pub auto_close_passes: i32,
    /// `BoatBuildingStation.KilledDuringWheelFinish`
    pub killed_during_wheel_finish: bool,
    /// `PlayerBoatLock.wrongCodes` and `lastWrongTime`
    pub wrong_codes: i32,
    pub last_wrong_time: Option<f32>,
    /// A `SmallEngine.fuelSystem`'s `cachedHasFuel`, `nextFuelCheckTime`, `pendingFuel`, and the tank's item at its last callback
    pub cached_has_fuel: bool,
    pub next_fuel_check: f32,
    pub pending_fuel: f32,
    pub fuel_item: Option<u64>,
}

/// `BuildingBlock`.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Block {
    /// `BuildingGrade.Enum` (W4's `ChangeGrade` sets it).
    pub grade: i32,
    pub skin: u64,
    /// `modelState` (`ConstructionSkin.DetermineConditionalModelState`): 0, conditional models
    /// are not evaluated yet.
    pub model_state: u64,
    /// `customColour`, 0 = none (only a load sets it: placement colours aren't ported).
    pub custom_colour: u32,
    /// Wallpaper of side 0 (`wallpaperID` …) and side 1 (`wallpaperID2` …).
    pub paper: [Paper; 2],
}

/// `DecayEntity`. Removing it (any kill) leaves its building and re-checks the split.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
#[component(on_remove = super::manager::on_decay_removed)]
pub struct Decay {
    /// `buildingID` (`BuildingManager`; 0 = none).
    pub building_id: u32,
    /// `timePlaced` (network time).
    pub time_placed: f32,
}

/// Placement saves for these entity types besides the shared ones.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Extra {
    /// A `Door` (marker; its `door` message is `base::door_model::save`'s).
    Door,
    /// `Workbench.Save`: `workbench.upgradeItemIds` from its inventory.
    Workbench,
}

/// The placement part of `Save(SaveInfo)` (network form): flags and skin, `decayEntity`,
/// `buildingBlock`, `door`, `workbench` (`growableEntity`: `farming::save`). Called from `entity::save::save`.
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let Some(p) = world.get::<Placed>(e)
        && let Some(b) = msg.base_entity.as_mut()
    {
        b.flags = p.flags;
        b.skinid = p.skin;
    }
    if let Some(d) = world.get::<Decay>(e) {
        msg.decay_entity = Some(Box::new(ProtoDecay {
            building_id: d.building_id,
            ..Default::default()
        }));
    }
    if let Some(b) = world.get::<Block>(e) {
        super::block_port::save(b, msg);
    }
    if crate::deployable::ctx::is(world, e, "Workbench") {
        msg.workbench = Some(Box::new(ProtoWorkbench {
            upgrade_item_ids: crate::deployable::farm::workbench_upgrades::saved_ids(world, e),
        }))
    }
}

/// `StopBeingDemolishable`/`StopBeingRotatable`: `SetFlagLocal(flag, false); SendNetworkUpdate()`.
pub fn stop_flag(world: &mut World, e: Entity, flag: i32) {
    crate::base::flags::set_local(world, e, flag, false);
    world.entity_mut(e).insert(NetworkDirty);
}

pub const STOP_DEMOLISHABLE: &str = "DecayEntity.StopBeingDemolishable";
pub const STOP_ROTATABLE: &str = "BuildingBlock.StopBeingRotatable";

/// The stops just armed on `e`, moved to lockstep's handler when it runs ([`placed_timers`] is
/// ours' clock).
pub fn invoke_stops(world: &mut World, e: Entity) {
    if !world.contains_resource::<crate::entity::invoke_handler::InvokeHandler>() {
        return;
    }
    let now = world.resource::<SimTime>().seconds();
    let Some(mut p) = world.get_mut::<Placed>(e) else { return };
    let stops = [(STOP_DEMOLISHABLE, p.stop_demolishable_at.take()), (STOP_ROTATABLE, p.stop_rotatable_at.take())];
    for (method, at) in stops {
        if let Some(at) = at {
            crate::entity::invoke_handler::invoke_randomized(world, e, method, at - now, -1.0, 0.0);
        }
    }
}

/// A live save's open placement windows (`persist::rehydrate::construction`) close when the
/// recording's did (`stream_pins` `window_closes`, on the pins' clock, which starts now); unseen
/// ones stay open. A window whose stop invoke the clock pins recorded closes there instead
/// (`clocks::decay`): vanilla runs one `StopBeing*` per window.
pub fn arm_window_closes(world: &mut World) {
    let Some((pins, clocked)) = world.get_resource::<crate::gather::pins::SpawnPins>().map(|p| {
        let c = &p.clocks;
        // clocks::frame's gate: otherwise the clock pins never fire
        let runs = c.recorded || !c.vehicle_decay.is_empty();
        let keys = |m: &std::collections::HashMap<String, _>| {
            if runs { m.keys().cloned().collect() } else { std::collections::HashSet::<String>::new() }
        };
        (p.stream.window_closes.clone(), (keys(&c.demolish_stop), keys(&c.rotate_stop)))
    }) else {
        return;
    };
    let now = world.resource::<SimTime>().seconds();
    for p in pins {
        let by_clock = match p.flag {
            flags::DEMOLISH => &clocked.0,
            flags::CAN_ROTATE => &clocked.1,
            _ => continue,
        };
        if by_clock.contains(&p.uid.to_string()) {
            continue;
        }
        let e = crate::entity::id_pins::pinned_entity(world, p.uid);
        let Some(mut placed) = e.and_then(|e| world.get_mut::<Placed>(e)) else {
            continue;
        };
        let at = Some(now + p.at as f32);
        match p.flag {
            flags::DEMOLISH => placed.stop_demolishable_at = at,
            flags::CAN_ROTATE => placed.stop_rotatable_at = at,
            _ => {}
        }
    }
}

/// port: DecayEntity.StopBeingDemolishable — the invokes,
/// every frame (Inbound).
/// port: BuildingBlock.StopBeingRotatable
#[crate::probe::hit]
pub fn placed_timers(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let mut due = Vec::new();
    with_query::<(Entity, &crate::entity::Networkable, &mut Placed), (), _>(world, |q, world| {
        for (e, n, mut p) in q.iter_mut(world) {
            if p.stop_demolishable_at.is_some_and(|t| t <= now) {
                p.stop_demolishable_at = None;
                due.push((n.id, e, flags::DEMOLISH));
            }
            if p.stop_rotatable_at.is_some_and(|t| t <= now) {
                p.stop_rotatable_at = None;
                due.push((n.id, e, flags::CAN_ROTATE));
            }
        }
    });
    due.sort_by_key(|d| (d.0, d.2));
    for (_, e, flag) in due {
        stop_flag(world, e, flag);
    }
}
