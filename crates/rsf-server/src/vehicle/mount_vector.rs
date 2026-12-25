//! Vector state path `BaseMountable._mounted` (`crate::watch::Field`): the rider (`Rider` +
//! the rider's `Mounted`), seated at its recorded position without `MountPlayer`'s side effects.

use bevy_ecs::prelude::*;

use super::{Mounted, Rider, mounted_on};
use crate::probe::V;
use crate::vector::Json;

fn set_mounted(w: &mut World, seat: Entity, v: &Json) -> Result<(), String> {
    let rider = crate::vector::net_entity(w, v)?;
    // BaseVehicle.SpawnMount's EnableSaving(enableSaving): live, children.json's `saved` carries it
    if super::super::base_vehicle::vehicle_parent(w, seat).is_some_and(|p| !crate::persist::held_saving::saves(w, p)) {
        crate::persist::save_list::disable_saving(w, seat);
    }
    seat_rider(w, seat, rider)
}

/// `seat`'s rider set to `rider`, seated where it stands, without `MountPlayer`'s side effects.
pub(super) fn seat_rider(w: &mut World, seat: Entity, rider: Option<Entity>) -> Result<(), String> {
    if mounted_on(w, seat) == rider {
        return Ok(());
    }
    if let Some(old) = mounted_on(w, seat) {
        w.entity_mut(old).remove::<Mounted>();
        w.entity_mut(seat).remove::<Rider>();
    }
    if let Some(p) = rider {
        let at = w.get::<crate::entity::Transform>(p).ok_or("rider has no Transform")?.position;
        let m = Mounted::new(w, seat, at);
        w.entity_mut(p).insert(m);
        w.entity_mut(seat).insert(Rider(p));
    }
    Ok(())
}

/// `player` seated on a new entity that is only `seat`'s net id (`vector::seat`).
pub fn seat_on_stand_in(w: &mut World, player: Entity, seat: crate::entity::NetId) -> Result<(), String> {
    let stand_in = w.spawn(crate::entity::Networkable { id: seat, prefab_id: 0, group: None, creation_frame: 0 }).id();
    seat_rider(w, stand_in, Some(player))
}

/// A live snapshot's rider (`BasePlayer.Load`'s `mounted.uid`: the player was seated when it was
/// taken). TODO: a disk load's `HandleMountedOnLoad` (MountPlayer, `AllowSleeperMounting`).
pub fn restore_rider(w: &mut World, player: Entity, mounted: u64) {
    let live = w.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    let seat = w.resource::<crate::entity::NetIndex>().0.get(&crate::entity::NetId(mounted)).copied();
    if let (true, Some(seat)) = (live && mounted != 0, seat)
        && super::super::prefab(w, seat).is_some_and(|i| i.is("BaseMountable"))
        && mounted_on(w, seat).is_none()
    {
        let _ = seat_rider(w, seat, Some(player));
    }
}

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "_mounted",
        read: |w, e| super::super::prefab(w, e).is_some_and(|i| i.is("BaseMountable")).then(|| mounted_on(w, e).map_or(V::Null, |p| V::ent(w, p))),
        set: Some(set_mounted),
    }
}

/// `class`'s truth seat fields of `e` (prefab constants a vector's pre must already hold).
fn seat_fields<'w>(w: &'w World, e: Entity, class: &str) -> Option<&'w crate::truth::vehicle::VehicleFields> {
    super::super::prefab(w, e).filter(|i| i.is(class)).and_then(|i| i.fields.vehicle.as_ref())
}

macro_rules! seat_consts {
    ($($path:literal, $class:literal => |$f:ident| $v:expr;)*) => {$(
        crate::probe::inventory::submit! {
            crate::watch::Field { path: $path, read: |w, e| seat_fields(w, e, $class).map(|$f| $v), set: None }
        }
    )*};
}

seat_consts! {
    "legacyDismount", "BaseMountable" => |f| V::Bool(f.dismount.legacy);
    // MountSyncType: RepositionPerFrame, Parent, ParentAIOnly
    "mountSyncType", "BaseMountable" => |f| V::Int(f.mount_parent.map_or(0, |ai| if ai { 2 } else { 1 }));
    // DismountStyle: Closest, Ordered
    "dismountStyle", "BaseVehicle" => |f| V::Int(if f.dismount.closest { 0 } else { 1 });
    "childMountableHandleDismountPoints", "BaseVehicle" => |f| V::Bool(f.dismount.child_handles);
}
