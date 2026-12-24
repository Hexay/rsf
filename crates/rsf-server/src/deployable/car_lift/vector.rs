//! The vector harness's invokers of the lift's calls whose port takes other params or is part of a longer body.

use bevy_ecs::prelude::{Entity, World};

use super::loot;
use crate::deployable::ctx::Rpc;
use crate::vector::{Cx, FromProbe, Json, Vector, fields};

/// The flags `this` had at entry. The tap reads neither them nor a Save of a destroyed entity, but the first
/// OnFlagsChanged of the call holds them as `old`. Without one no flag changed, if the callees were probed at all:
/// every call reaches IOStateChanged.
fn set_entry_flags(world: &mut World, v: &Vector, e: Entity) -> Result<(), String> {
    if v.this().is_some_and(|n| n.v.contains_key("flags")) {
        return Ok(());
    }
    let _setup = crate::probe::muted();
    let call = |f: &str| v.calls.iter().find(|c| c.f == f && c.ent == v.ent);
    match call("ModularCarGarage.OnFlagsChanged").and_then(|c| c.args.get("old")) {
        Some(flags) => fields::set(world, e, "flags", flags),
        None if call("ModularCarGarage.IOStateChanged").is_some() => Ok(()),
        None => Err("ModularCarGarage.flags of a destroyed lift: not recorded".into()),
    }
}

const TRIGGER_CAR: &str = "occupantTrigger.<carOccupant>k__BackingField";

/// The trigger's car, where the capture walked to it but recorded no edge. The probes of OnFlagsChanged and
/// UpdateOccupantMode walk two (car-lift.toml `graph`): `lockedOccupant` and the trigger's car.
fn set_trigger_car(world: &mut World, v: &Vector, lift: Entity) -> Result<(), String> {
    let Some(this) = v.this() else { return Ok(()) };
    if this.v.contains_key(TRIGGER_CAR) || this.v.get("lockedOccupant") != Some(&Json::Null) {
        return Ok(());
    }
    let Some(car) = v.pre.nodes.iter().find(|n| n.ty == "ModularCar") else { return Ok(()) };
    let id = car.id.ok_or("the trigger's car: no net id")?;
    fields::set(world, lift, TRIGGER_CAR, &id.into())
}

pub fn update_occupant_mode(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let lift = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    set_trigger_car(world, v, lift)?;
    super::update_occupant_mode(world, lift);
    Ok(None)
}

pub fn on_flags_changed(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let lift = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    let old = i32::from_probe(&mut Cx::new(world, v), "old")?;
    let next = i32::from_probe(&mut Cx::new(world, v), "next")?;
    {
        // the call finds the new flags already written; a destroyed lift has no Save that holds them
        let _setup = crate::probe::muted();
        fields::set(world, lift, "flags", &next.into())?;
    }
    set_trigger_car(world, v, lift)?;
    super::on_flags_changed(world, lift, old, next);
    Ok(None)
}

/// `DoServerDestroy` on `this`: the lift's, then IOEntity's; its record is opened here to span both.
pub fn do_server_destroy(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    set_entry_flags(world, v, e)?;
    let ent = world.get::<crate::entity::Networkable>(e).map(|n| n.id.0);
    let _rec = crate::probe::open("ModularCarGarage.DoServerDestroy", true, false, || None, |s| s.ent = ent);
    super::let_the_car_go(world, e);
    crate::io::spawn::on_kill(world, e);
    Ok(crate::vector::ret_json(world, None))
}

/// `PlayerStoppedLooting` on `this`: StorageContainer's `Open` off (`loot::panel`), then the lift's.
pub fn player_stopped_looting(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let e = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    let player = Entity::from_probe(&mut Cx::new(world, v), "player")?;
    crate::loot::panel::set_open(world, e, false);
    loot::player_stopped_looting(world, e, player);
    Ok(None)
}

pub fn module_for_item(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let lift = Entity::from_probe(&mut Cx::new(world, v), "this")?;
    let item = crate::vehicle::modular_car::vector::item(world, v, "item")?;
    Ok(Some(loot::try_get_module_for_item(world, lift, &item).is_some().into()))
}

pub fn selected(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let rpc = Rpc::from_probe(&mut Cx::new(world, v), "msg")?;
    let uid = rpc.args.first_chunk().map(|b| u64::from_le_bytes(*b)).ok_or("no item id in the message")?;
    loot::selected(world, rpc.player, rpc.target, uid);
    Ok(None)
}
