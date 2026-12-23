//! ModularCarGarage on the live server: its fields (`rsf_io::garage`), `vehicleLift` in its record and the
//! player zone's flag; its On is the io node's (`rsf_io::device::cable`).
//! TODO(exact): the occupant car and all that hangs on it (grab and snap, the lift's motion, the RPCs, looting):
//! truth has neither the OccupantZone's place on the prefab (`joint2/joint3` above it) nor the LiftUp clip.

use bevy_ecs::prelude::*;
use rsf_io::garage::{Garage, OccupantLock, update_player_obstructing};
use rsf_physics::QueryFilter;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, VehicleLift};

use crate::entity::Networkable;
use crate::entity::net_cached::with_query;
use crate::entity::trigger_port::prefab_trigger;
use crate::persist::load::SavedRecord;
use crate::physics::Physics;

const PLAYER_TRIGGER: &str = "playerTrigger";

#[derive(Component, Debug, Clone, Default)]
pub struct CarLift {
    pub garage: Garage,
    /// `playerTrigger.HasAnyContents` as the last physics step left it.
    player_inside: bool,
}

/// port: ModularCarGarage.ServerInit
/// TODO(exact): a loaded lift keeps its record's occupant state, where vanilla's starts empty and finds the car again.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if !super::ctx::is(world, e, "ModularCarGarage") || world.get::<CarLift>(e).is_some() {
        return;
    }
    let mut garage = Garage { magnet_snap: true, has_player_trigger: prefab_trigger(world, e, PLAYER_TRIGGER).is_some(), ..Garage::default() };
    if let Some(m) = world.get::<SavedRecord>(e).and_then(|r| r.0.vehicle_lift.as_deref()) {
        garage.platform_is_occupied = m.platform_is_occupied;
        garage.has_editable_occupant = m.editable_occupant;
        garage.has_driveable_occupant = m.driveable_occupant;
        garage.occupant_lock_state = match m.occupant_lock_state {
            1 => OccupantLock::NoLock,
            2 => OccupantLock::HasLock,
            _ => OccupantLock::CannotHaveLock,
        };
    }
    world.entity_mut(e).insert(CarLift { garage, player_inside: false });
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

fn player_zone_occupied(world: &World, e: Entity) -> bool {
    let Some((volume, layers)) = prefab_trigger(world, e, PLAYER_TRIGGER) else { return false };
    let mut hits = Vec::new();
    world.resource::<Physics>().world.trigger_overlap(&volume, &QueryFilter::mask(layers), &mut hits);
    !hits.is_empty()
}

/// FixedUpdate's player-zone part, on the contents the step before left; then this step's.
/// TODO(exact): one FixedUpdate per frame that stepped physics, also when it held several steps.
pub fn frame(world: &mut World) {
    if !crate::vehicle::hurt::physics_stepped(world) {
        return;
    }
    let mut lifts: Vec<(u64, Entity)> =
        with_query::<(Entity, &Networkable), With<CarLift>, _>(world, |q, world| q.iter(world).map(|(e, n)| (n.id.0, e)).collect());
    lifts.sort_unstable();
    for (_, e) in lifts {
        let Some(inside) = world.get::<CarLift>(e).filter(|l| l.garage.has_player_trigger).map(|l| l.player_inside) else { continue };
        if let Some(id) = crate::io::node_id(world, e) {
            crate::io::with_io(world, |io| update_player_obstructing(io, id, inside));
        }
        let now = player_zone_occupied(world, e);
        if now != inside
            && let Some(mut l) = world.get_mut::<CarLift>(e)
        {
            l.player_inside = now;
        }
    }
}
