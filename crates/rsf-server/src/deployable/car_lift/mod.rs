//! ModularCarGarage on the live server: its rules are `rsf_io::garage`, its On is the io node's
//! (`rsf_io::device::cable`); here its record, triggers, life cycle and FixedUpdate. The platform's clip and poses:
//! [`platform`]; the car on it: [`host`]. Without `carlift.json` a lift has no occupant.
//! Its RPCs: [`rpc`]; its panel: [`loot`].

mod fields;
pub mod host;
pub mod loot;
pub mod platform;
pub mod rpc;
mod vector;
pub mod zone;

use bevy_ecs::prelude::*;
use rsf_io::garage::{self, Garage, GarageEnv, LiftState, OccupantLock};
use rsf_physics::Vec3;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, VehicleLift};

use crate::base::flags;
use crate::entity::net_cached::with_query;
use crate::entity::trigger_port::prefab_trigger;
use crate::entity::{NetId, Networkable, networkable_port};
use crate::persist::load::SavedRecord;
use crate::vehicle::engine::Engine;
use crate::vehicle::modular_car::lift_hold;
use host::with_lift;

const PLAYER_TRIGGER: &str = "playerTrigger";

#[derive(Component, Debug, Clone, Default)]
pub struct CarLift {
    pub garage: Garage,
    pub anim: platform::Anim,
    /// `playerTrigger.HasAnyContents` as the last physics step left it.
    player_inside: bool,
    /// `occupantTrigger.entityContents`, first entered first, and its `carOccupant`.
    /// TODO(exact): a HashSet reuses the slots of those that left.
    in_zone: Vec<Entity>,
    trigger_car: Option<Entity>,
    /// `lootingPlayers`. TODO(exact): a HashSet reuses the slots of those that left.
    looting: Vec<Entity>,
    /// `magnetSnap.prevSnapLocation`.
    prev_snap: Vec3,
    /// A live snapshot's lift, whose triggers fill only at the next physics step.
    awaits_zone: bool,
    /// The flags being written are the graph's, which recorded their OnFlagsChanged (`rsf_io::garage`).
    graph_flags: bool,
}

/// port: ModularCarGarage.ServerInit
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !super::ctx::is(world, e, "ModularCarGarage") || world.get::<CarLift>(e).is_some() {
        return;
    }
    let garage = Garage { has_player_trigger: prefab_trigger(world, e, PLAYER_TRIGGER).is_some(), ..Garage::default() };
    world.entity_mut(e).insert(CarLift { garage, ..Default::default() });
    let prev_snap = platform::snap_pose(world, e).map_or(Vec3::ZERO, |s| s.0);
    if let Some(mut l) = world.get_mut::<CarLift>(e) {
        l.prev_snap = prev_snap;
    }
    if world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save) {
        resume(world, e);
    } else {
        with_lift(world, e, |io, env, id, g| garage::server_init(io, env, id, g));
    }
}

/// A lift of a running vanilla server's state: at rest where its record's occupant put it.
fn resume(world: &mut World, e: Entity) {
    let record = world.get::<SavedRecord>(e).and_then(|r| r.0.vehicle_lift.as_deref().cloned()).unwrap_or_default();
    let open = flags::has(world, e, rsf_io::graph::OPEN) || flags::has(world, e, rsf_io::graph::RESERVED9);
    let up = open || (record.editable_occupant && !record.driveable_occupant);
    let length = platform::def(world, e).map_or(0.0, |d| d.length);
    let Some(mut l) = world.get_mut::<CarLift>(e) else { return };
    l.anim.sampled = Some(if up { length } else { 0.0 });
    l.awaits_zone = true;
    let g = &mut l.garage;
    g.magnet_snap = true;
    g.vehicle_lift_state = if up { LiftState::Up } else { LiftState::Down };
    g.platform_is_occupied = record.platform_is_occupied;
    g.has_editable_occupant = record.editable_occupant;
    g.has_driveable_occupant = record.driveable_occupant;
    g.occupant_lock_state = match record.occupant_lock_state {
        1 => OccupantLock::NoLock,
        2 => OccupantLock::HasLock,
        _ => OccupantLock::CannotHaveLock,
    };
    let prev_snap = platform::snap_pose(world, e).map_or(Vec3::ZERO, |s| s.0);
    if let Some(mut l) = world.get_mut::<CarLift>(e) {
        l.prev_snap = prev_snap;
    }
}

/// port: ModularCarGarage.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let Some(l) = world.get::<CarLift>(e) else { return };
    let s = rsf_io::saves::garage_save(&l.garage);
    msg.vehicle_lift = Some(Box::new(VehicleLift {
        platform_is_occupied: s.platform_is_occupied,
        editable_occupant: s.editable_occupant,
        driveable_occupant: s.driveable_occupant,
        occupant_lock_state: s.occupant_lock_state,
    }));
}

/// `carOccupant`.
fn car_occupant(world: &World, l: &CarLift) -> Option<Entity> {
    let locked = l.garage.locked_occupant.and_then(|id| networkable_port::find(world, NetId(id)));
    locked.or(l.trigger_car).filter(|&c| world.get::<Networkable>(c).is_some())
}

/// `carOccupant`, once fully spawned.
fn occupant(world: &World, l: &CarLift) -> Option<Entity> {
    car_occupant(world, l).filter(|&c| networkable_port::is_fully_spawned(world, c))
}

/// Around the graph's flags reaching a lift (`io::flush`).
pub fn set_graph_flags(world: &mut World, e: Entity, on: bool) {
    if let Some(mut l) = world.get_mut::<CarLift>(e) {
        l.graph_flags = on;
    }
}

/// `OnFlagsChanged` of any entity, for changes made inside and outside the graph.
pub fn flags_changed(world: &mut World, e: Entity, old: i32, next: i32) {
    let Some(l) = world.get::<CarLift>(e) else { return };
    let _recorded = l.graph_flags.then(crate::probe::muted);
    on_flags_changed(world, e, old, next);
}

/// port: ModularCarGarage.OnFlagsChanged
#[crate::probe::port(this = lift, vector = vector::on_flags_changed)]
fn on_flags_changed(world: &mut World, lift: Entity, old: i32, next: i32) {
    let _ = (old, next);
    update_occupant_mode(world, lift);
}

/// port: ModularCarGarage.UpdateOccupantMode — `rsf_io::garage`'s, on the flags the world has.
#[crate::probe::port(this = lift, vector = vector::update_occupant_mode)]
fn update_occupant_mode(world: &mut World, lift: Entity) {
    let Some(l) = world.get::<CarLift>(lift) else { return };
    let Some(car) = occupant(world, l) else { return };
    let editable = l.garage.has_editable_occupant && l.garage.vehicle_lift_state == LiftState::Up;
    let on = flags::has(world, lift, flags::ON);
    lift_hold::set_mode(world, car, editable, on);
}

/// `MoveLiftUp` / `MoveLiftDown`, from InvokeHandler.
pub fn move_lift(world: &mut World, e: Entity, up: bool) {
    let Some(move_time) = platform::def(world, e).map(|d| d.move_time) else { return };
    let step = if up { garage::move_lift_up } else { garage::move_lift_down };
    with_lift(world, e, |_, env, id, _| step(env, id, move_time));
}

/// port: ModularCarGarage.ReleaseOccupant
#[crate::probe::hit]
fn release_occupant(world: &mut World, e: Entity) {
    with_lift(world, e, |_, env, id, g| garage::release_occupant(env, id, g));
}

/// `DoServerDestroy` of any entity.
pub fn on_kill(world: &mut World, e: Entity) {
    if world.get::<CarLift>(e).is_some() {
        do_server_destroy(world, e);
    }
}

/// port: ModularCarGarage.DoServerDestroy — then IOEntity's (`io::spawn::on_kill`).
#[crate::probe::hit(vector = vector::do_server_destroy)]
fn do_server_destroy(world: &mut World, e: Entity) {
    let_the_car_go(world, e);
}

fn let_the_car_go(world: &mut World, e: Entity) {
    let Some(l) = world.get::<CarLift>(e) else { return };
    if occupant(world, l).is_none() {
        return;
    }
    let driveable = l.garage.has_driveable_occupant;
    release_occupant(world, e);
    let car = world.get::<CarLift>(e).and_then(|l| l.trigger_car);
    if let Some(car) = car.filter(|_| !driveable) {
        crate::entity::kill::kill_mode(world, car, rsf_net::DestroyMode::GIB);
    }
}

fn lifts(world: &mut World) -> Vec<Entity> {
    let mut lifts: Vec<(u64, Entity)> =
        with_query::<(Entity, &Networkable), With<CarLift>, _>(world, |q, world| q.iter(world).map(|(e, n)| (n.id.0, e)).collect());
    lifts.sort_unstable();
    lifts.into_iter().map(|(_, e)| e).collect()
}

/// Each lift's FixedUpdate, on the trigger contents the step before left.
pub fn fixed_step(world: &mut World) {
    for e in lifts(world) {
        forget_gone(world, e);
        if world.get::<CarLift>(e).is_some_and(|l| !l.awaits_zone) {
            fixed_update(world, e);
        }
    }
}

/// port: ModularCarGarage.FixedUpdate
#[crate::probe::hit]
fn fixed_update(world: &mut World, e: Entity) {
    // its flag reaches OnFlagsChanged before UpdateCarOccupant
    with_lift(world, e, |io, env, id, g| {
        if g.has_player_trigger {
            let any = env.player_trigger_has_any_contents(id);
            garage::update_player_obstructing(io, id, any);
        }
    });
    let refresh = with_lift(world, e, |io, env, id, g| {
        garage::fixed_update(io, env, id, g);
        std::mem::take(&mut g.loot_pending)
    });
    if refresh == Some(true) {
        loot::refresh_loot(world, e);
        with_lift(world, e, |io, env, id, g| {
            garage::refresh_lift_state(io, env, id, g, false);
            garage::hold_occupant(io, env, id, g);
        });
    }
}

/// Killed cars leave the trigger and the lock (Unity's null); a replay's pinned car has no body to hold.
fn forget_gone(world: &mut World, e: Entity) {
    let Some(l) = world.get::<CarLift>(e) else { return };
    let live = |c: Entity| world.get::<Networkable>(c).is_some();
    let in_zone: Vec<Entity> = l.in_zone.iter().copied().filter(|&c| live(c)).collect();
    let trigger_car = l.trigger_car.filter(|&c| live(c)).or(in_zone.first().copied());
    let held = |id: u64| networkable_port::find(world, NetId(id)).is_some_and(|c| world.get::<Engine>(c).is_some());
    let locked = l.garage.locked_occupant.filter(|&id| held(id));
    if (&in_zone, trigger_car, locked) == (&l.in_zone, l.trigger_car, l.garage.locked_occupant) {
        return;
    }
    if let Some(mut l) = world.get_mut::<CarLift>(e) {
        (l.in_zone, l.trigger_car, l.garage.locked_occupant) = (in_zone, trigger_car, locked);
    }
}
