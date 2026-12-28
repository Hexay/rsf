//! `BoomBox` and `PhoneController` state as vector fields, by vanilla's names.

use bevy_ecs::prelude::{Entity, World};
use serde_json::Value;

use super::phone::Phone;
use super::stations::{BoomBox, boom_box};
use crate::entity::{NetId, NetIndex};
use crate::probe::{V, inventory};
use crate::watch::Field;

fn edit(w: &mut World, e: Entity, f: impl FnOnce(&mut BoomBox)) -> Result<(), String> {
    let mut b = boom_box(w, e).ok_or("no BoomBox")?;
    f(&mut b);
    w.entity_mut(e).insert(b);
    Ok(())
}

fn set_station(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let url = v.as_str().ok_or_else(|| format!("not a string: {v}"))?.to_owned();
    edit(w, e, |b| b.radio_ip = url)
}

fn set_assigned(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let id = v.as_u64().ok_or_else(|| format!("not an id: {v}"))?;
    edit(w, e, |b| b.assigned_by = id)
}

fn set_user(w: &mut World, e: Entity, v: &Value) -> Result<(), String> {
    let id = v.as_u64().ok_or_else(|| format!("not an id: {v}"))?;
    let user = w.resource::<NetIndex>().0.get(&NetId(id)).copied();
    if id != 0 && user.is_none() {
        return Err(format!("no entity {id}"));
    }
    super::phone::ensure(w, e);
    w.get_mut::<Phone>(e).ok_or("no Phone")?.current_player = user;
    Ok(())
}

inventory::submit! {
    Field {
        path: "BoxController.<CurrentRadioIp>k__BackingField",
        read: |w, e| boom_box(w, e).map(|b| V::from(b.radio_ip.as_str())),
        set: Some(set_station),
    }
}
inventory::submit! {
    Field { path: "BoxController.AssignedRadioBy", read: |w, e| boom_box(w, e).map(|b| V::Id(b.assigned_by)), set: Some(set_assigned) }
}
inventory::submit! {
    Field {
        path: "Controller.currentPlayerRef.uid",
        read: |w, e| w.get::<Phone>(e).map(|p| V::Id(p.current_player.map_or(0, |u| crate::deployable::ctx::net_id(w, u)))),
        set: Some(set_user),
    }
}
