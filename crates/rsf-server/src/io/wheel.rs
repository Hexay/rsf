//! ElectricWaterWheel's host side: its WaterWheelMountable child (`OnChildAdded` sets
//! `waterWheelMountableRef`; linked here once the child exists) and the child's state the wheel's
//! `PowerUpdate` reads (`vehicle::waterwheel`).

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;

use super::IoState;
use crate::entity::{NetId, NetIndex, Networkable};

/// Per frame, before the IO queues: a wheel without its ref takes its mountable child's id.
pub fn link_mountables(world: &mut World) {
    let pending: Vec<(u64, Entity)> = {
        let s = world.resource::<IoState>();
        s.io.nodes
            .of(|k| matches!(k, Kind::Wheel(_)))
            .filter(|n| matches!(&n.kind, Kind::Wheel(w) if w.mountable_ref.is_none()))
            .filter_map(|n| Some((n.id, *s.ents.get(&n.id)?)))
            .collect()
    };
    for (id, e) in pending {
        let child = crate::children::children_of(world, e).into_iter().find(|&c| crate::vehicle::waterwheel::is(world, c));
        let Some(uid) = child.and_then(|c| world.get::<Networkable>(c)).map(|n| n.id.0) else { continue };
        if let Kind::Wheel(w) = &mut world.resource_mut::<IoState>().io.m(id).kind {
            w.mountable_ref = Some(uid);
        }
    }
}

/// [`rsf_io::env::Env::wheel_mountable`]: the seat's `(AnyMounted(), Reserved11)`.
pub fn mountable_state(world: &World, id: u64) -> Option<(bool, bool)> {
    let e = *world.get_resource::<NetIndex>()?.0.get(&NetId(id))?;
    crate::vehicle::waterwheel::is(world, e).then(|| crate::vehicle::waterwheel::state(world, e))
}
