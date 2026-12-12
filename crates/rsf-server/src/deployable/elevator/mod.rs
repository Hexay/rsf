//! Elevator floors and their lift (`Elevator`, `ElevatorLift`): floors stack on Elevator sockets,
//! the top floor (Reserved1) owns the lift; shaft power over the links (rsf-io `elevator`), calls
//! and the lift's moves (`lift.rs`), Save/Load and the kill cascade. See docs/server/DEPLOYABLES.md
//! § Elevator.

pub mod colliders;
mod fields;
pub mod lift;
mod links;
pub mod static_load;
pub mod statics;
pub mod triggers;

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};
use rsf_proto::generated::protobuf::{Elevator as ProtoElevator, ElevatorLift as ProtoLift, Entity as ProtoEntity};

use crate::base::flags::{BUSY, RESERVED1, RESERVED5, RESERVED8};
use crate::deployable::ctx;
use crate::emit::live::getters::{elevator_is_top, io_is_powered as is_powered};
use crate::entity::{NetId, NetIndex, Networkable, Transform};
pub use links::{Dir, broadcast, in_direction};

/// `Elevator.Floor` and `liftEntity` (an `EntityRef`: resolved by net id); whether
/// `FloorBlockerVolume` is inactive (`colliders`; active in the prefab).
#[derive(Component, Debug, Clone, Copy, Default, PartialEq)]
pub struct Elevator {
    pub floor: i32,
    pub lift: Option<NetId>,
    pub blocker_off: bool,
}

/// `ElevatorLift.ownerElevator`.
#[derive(Component, Debug, Clone, Copy, PartialEq)]
pub struct Lift {
    pub owner: NetId,
}

/// The ported floor class: `Elevator`, not the monuments' `ElevatorStatic`.
pub fn is(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "Elevator") && !ctx::is(world, e, "ElevatorStatic")
}

fn field(world: &World, e: Entity, name: &str) -> Option<serde_json::Value> {
    ctx::prefab(world, e)?.io.as_ref()?.get(name).cloned()
}

fn field_f32(world: &World, e: Entity, name: &str, default: f32) -> f32 {
    field(world, e, name).and_then(|v| v.as_f64()).map_or(default, |v| v as f32)
}

fn state(world: &World, e: Entity) -> Elevator {
    world.get::<Elevator>(e).copied().unwrap_or_default()
}

fn update_state(world: &mut World, e: Entity, f: impl FnOnce(&mut Elevator)) {
    let mut s = state(world, e);
    f(&mut s);
    world.entity_mut(e).insert(s);
}

fn by_id(world: &World, id: Option<NetId>) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&id?).copied()
}

/// `liftEntity.Get(true)`.
pub fn lift_of(world: &World, e: Entity) -> Option<Entity> {
    by_id(world, state(world, e).lift)
}

/// `ElevatorLift.owner`.
pub fn owner_of(world: &World, lift: Entity) -> Option<Entity> {
    by_id(world, world.get::<Lift>(lift).map(|l| l.owner))
}

pub fn floor(world: &World, e: Entity) -> i32 {
    state(world, e).floor
}

fn position(world: &World, e: Entity) -> Vec3 {
    world.get::<Transform>(e).map_or(Vec3::ZERO, |t| t.position.into())
}

/// port: Elevator.GetWorldSpaceFloorPosition — `FloorHeight` (3 unless overridden) per floor
/// below this one, less one metre.
#[crate::probe::hit]
pub fn floor_position(world: &World, e: Entity, target: i32) -> Vec3 {
    if static_load::is(world, e) {
        return statics::floor_position(world, e, target);
    }
    let height = match field_f32(world, e, "FloorHeightOverride", 0.0) {
        h if h > 0.0 => h,
        _ => 3.0,
    };
    let s = (floor(world, e) - target) as f32 * height;
    let v = v3(0.0 * s, s - 1.0, 0.0 * s);
    position(world, e) - v
}

crate::probe::inventory::submit! { crate::probe::Port("Elevator.OnDeployed") }

/// port: Elevator.OnDeployed — the floor below loses Reserved1 (its lift goes), this one is
/// the top, one floor higher, with the lift; then the shaft's power.
#[crate::probe::hit]
pub fn on_deployed(world: &mut World, e: Entity, deployed_by: Entity) {
    if !is(world, e) {
        return;
    }
    let _p = crate::probe::call(world, "Elevator.OnDeployed", |w| crate::probe::Site {
        ent: crate::probe::ent(w, e),
        user: crate::probe::user(w, deployed_by),
        v: vec![("deployedBy", crate::probe::V::ent(w, deployed_by))],
    });
    if let Some(below) = in_direction(world, e, Dir::Down) {
        crate::base::flags::set_local(world, below, RESERVED1, false);
        let f = floor(world, below) + 1;
        update_state(world, e, |s| s.floor = f);
    }
    crate::base::flags::set_local(world, e, RESERVED1, true);
    update_child_entities(world, e, true);
    ctx::update(world, e);
    refresh_power_status(world, e);
}

/// port: Elevator.UpdateChildEntities — the top floor spawns its lift at its own floor
/// (`LiftRoot` = the root's rotation: `liftSpawnPoint` is unrotated) and keeps its CanMove flag;
/// any other floor kills its lift.
#[crate::probe::hit]
pub fn update_child_entities(world: &mut World, e: Entity, top: bool) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id) else { return };
    if !top {
        if let Some(l) = lift_of(world, e) {
            crate::entity::kill::kill(world, l);
        }
        update_state(world, e, |s| s.lift = None);
        return;
    }
    if lift_of(world, e).is_none() {
        let spawned = spawn_lift(world, e, id);
        update_state(world, e, |s| s.lift = spawned);
    }
    if let Some(l) = lift_of(world, e) {
        world.entity_mut(l).insert(Lift { owner: id });
        let on = is_powered(world, e);
        ctx::set(world, l, RESERVED5, on);
    }
}

fn spawn_lift(world: &mut World, e: Entity, owner: NetId) -> Option<NetId> {
    let path = field(world, e, "LiftEntityPrefab")?.as_str()?.to_ascii_lowercase();
    let prefab = world.resource::<crate::truth::Prefabs>().id_of(&path)?;
    let pos = floor_position(world, e, floor(world, e));
    let rot = crate::entity::bounds::transform_rotation(world, e);
    let stored = crate::entity::bounds::StoredRotation::new(rot);
    let l = crate::entity::spawn::create_prefab_with(world, None, prefab, pos.into(), stored.euler, crate::math::Vec3::new(1.0, 1.0, 1.0), (stored, Lift { owner }))?;
    crate::building::unplanned::before_server_init(world, l);
    crate::lifecycle::server_init(world, l);
    crate::entity::network::send_network_update_immediate(world, l);
    world.get::<Networkable>(l).map(|n| n.id)
}

/// port: Elevator.RefreshPowerStatus — Reserved8 on every floor of the shaft when any has
/// input 2 powered.
#[crate::probe::hit]
pub fn refresh_power_status(world: &mut World, e: Entity) {
    let shaft = broadcast(world, e);
    let any = shaft.iter().any(|&x| has_power_input(world, x));
    for x in shaft {
        ctx::set(world, x, RESERVED8, any);
    }
}

fn has_power_input(world: &World, e: Entity) -> bool {
    crate::io::node_id(world, e).is_some_and(|id| rsf_io::elevator::has_power_input(&world.resource::<crate::io::IoState>().io, id))
}

/// port: Elevator.CallElevator — the shaft's top floor moves the lift to this one.
#[crate::probe::hit]
pub fn call_elevator(world: &mut World, e: Entity) {
    if ctx::is(world, e, "ElevatorStatic") {
        return statics::call_elevator(world, e);
    }
    let to = floor(world, e);
    for x in broadcast(world, e) {
        if elevator_is_top(world, x) {
            lift::request_move_lift_to(world, x, to);
        }
    }
}

/// port: Elevator.OnFlagsChanged — a Reserved1 change (not while loading) spawns or kills the
/// lift; the lift's CanMove follows IsPowered.
#[crate::probe::hit]
pub fn on_flags_changed(world: &mut World, e: Entity, old: i32, new: i32) {
    colliders::on_flags_changed(world, e, old, new);
    if !is(world, e) {
        return;
    }
    if (old ^ new) & RESERVED1 != 0 && !world.contains_resource::<crate::stability::LoadingSave>() {
        update_child_entities(world, e, new & RESERVED1 != 0);
        ctx::update(world, e);
    }
    if let Some(l) = lift_of(world, e) {
        let on = is_powered(world, e);
        ctx::set(world, l, RESERVED5, on);
    }
}

/// port: Elevator.DoServerDestroy → Cleanup — the lift goes, the floor below is
/// the top again, the floors above gib; the shaft's power is refreshed without this one.
/// port: Elevator.DestroyShared
#[crate::probe::hit]
pub fn on_kill(world: &mut World, e: Entity) {
    if !is(world, e) {
        return;
    }
    if let Some(l) = lift_of(world, e) {
        crate::entity::kill::kill(world, l);
    }
    if let Some(below) = in_direction(world, e, Dir::Down) {
        ctx::set(world, below, RESERVED1, true);
    }
    if let Some(above) = in_direction(world, e, Dir::Up) {
        crate::entity::kill::kill_mode(world, above, rsf_net::DestroyMode::GIB);
    }
    if let Some(id) = crate::io::node_id(world, e) {
        crate::io::with_io(world, |io| rsf_io::elevator::clear_shaft_power(io, id));
    }
    refresh_power_status(world, e);
}

/// port: Elevator.Load — floor and lift ref, owner ref;
/// Busy (floor) and the lift's direction flags cleared. A lift (`syncPosition`) starts
/// BaseEntity.ServerInit's position tick.
/// port: ElevatorLift.Load
/// port: ElevatorLift.PostServerLoad
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let r = world.get::<crate::persist::load::SavedRecord>(e).map(|r| r.0.clone());
    let statik = static_load::is(world, e);
    if let Some(m) = r.as_ref().and_then(|r| r.elevator.as_ref()).filter(|_| statik || is(world, e)) {
        let lift = (m.spawned_lift.0 != 0).then_some(NetId(m.spawned_lift.0));
        world.entity_mut(e).insert(Elevator { floor: m.floor, lift, ..Default::default() });
        colliders::on_load(world, e);
        crate::base::flags::set_local(world, e, BUSY, false);
        if statik {
            static_load::load(world, e, m);
        }
    }
    if let Some(m) = r.as_ref().and_then(|r| r.elevator_lift.as_ref()) {
        world.entity_mut(e).insert(Lift { owner: NetId(m.owner.0) });
        lift::clear_direction(world, e);
    }
    if world.get::<Lift>(e).is_some() {
        crate::item_physics::net_position::start_synced(world, e);
    }
}

/// port: Elevator.Save
/// port: ElevatorLift.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let statik = static_load::is(world, e);
    if statik || is(world, e) {
        let s = state(world, e);
        let lift = rsf_proto::generated::global::NetworkableId(s.lift.map_or(0, |n| n.0));
        let mut m = ProtoElevator { floor: s.floor, spawned_lift: lift, ..Default::default() };
        if statik {
            static_load::save(world, e, &mut m);
        }
        msg.elevator = Some(Box::new(m));
    }
    if let Some(l) = world.get::<Lift>(e) {
        let mut m = ProtoLift::default();
        if let Some(o) = by_id(world, Some(l.owner)) {
            m.owner = rsf_proto::generated::global::NetworkableId(l.owner.0);
            m.top_elevator_height = position(world, o).y;
        }
        msg.elevator_lift = Some(Box::new(m));
    }
}
