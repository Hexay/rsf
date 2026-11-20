//! Vector state path `BaseMountable._mounted` (`crate::watch::Field`): the rider (`Rider` +
//! the rider's `Mounted`), seated at its recorded position without `MountPlayer`'s side effects.

use bevy_ecs::prelude::*;

use super::{Mounted, Rider, mounted_on};
use crate::probe::V;
use crate::vector::Json;

fn set_mounted(w: &mut World, seat: Entity, v: &Json) -> Result<(), String> {
    let rider = crate::vector::net_entity(w, v)?;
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

crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "_mounted",
        read: |w, e| super::super::prefab(w, e).is_some_and(|i| i.is("BaseMountable")).then(|| mounted_on(w, e).map_or(V::Null, |p| V::ent(w, p))),
        set: Some(set_mounted),
    }
}
