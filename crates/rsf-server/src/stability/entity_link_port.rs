//! `EntityLink` / `EntityLinkEx` members over `stability::links::Links` (link `i` = socket `i`),
//! plus small `Socket_Base` / `CornerSocket` members (EntityLink.cs, EntityLinkEx.cs,
//! Socket_Base.cs, CornerSocket.cs). Breadth pass: unwired.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::Vec3;

use super::defs::BlockDef;
use super::links::{Link, Links, pose};
use rsf_physics::vanilla::rotate_managed;

use super::socket::{Pose, can_connect};
use crate::building::socket_def::Socket;

/// port: EntityLink.Setup — `capacity` 1 for a monogamous socket, else `int.MaxValue`.
#[crate::probe::hit]
pub fn capacity(socket: &Socket) -> usize {
    if socket.monogamous { 1 } else { i32::MAX as usize }
}

/// port: EntityLink.EnterPool — owner, socket, capacity and edges reset; ours' link holds only
/// its connections, which `Clear` empties first.
#[crate::probe::hit]
pub fn enter_pool(_link: &mut Link) {}

/// port: EntityLink.LeavePool — nothing.
#[crate::probe::hit]
pub fn leave_pool(_link: &mut Link) {}

/// port: EntityLink.IsMale
#[crate::probe::hit]
pub fn is_male(links: &Links, i: usize) -> bool {
    links.def.sockets[i].male
}

/// port: EntityLink.IsFemale
#[crate::probe::hit]
pub fn is_female(links: &Links, i: usize) -> bool {
    links.def.sockets[i].female
}

/// port: EntityLink.CanConnect — neither side full, then `socket.CanConnect` at both owners' poses.
#[crate::probe::hit]
pub fn link_can_connect(world: &World, a: Entity, ai: usize, b: Option<(Entity, usize)>) -> bool {
    let Some(la) = world.get::<Links>(a) else { return false };
    if la.is_occupied(ai) {
        return false;
    }
    let Some((b, bi)) = b else { return false };
    let Some(lb) = world.get::<Links>(b) else { return false };
    if lb.is_occupied(bi) {
        return false;
    }
    let (Some(pa), Some(pb)) = (pose(world, a), pose(world, b)) else { return false };
    can_connect(&la.def.sockets[ai], pa, &lb.def.sockets[bi], pb)
}

/// port: EntityLink.Clear — this link removed from each connection's list, then emptied.
#[crate::probe::hit]
pub fn clear(world: &mut World, e: Entity, i: usize) {
    let Some(conns) = world.get::<Links>(e).map(|l| l.links[i].connections.clone()) else { return };
    for (other, j) in conns {
        if let Some(mut ol) = world.get_mut::<Links>(other)
            && let Some(pos) = ol.links[j].connections.iter().position(|&c| c == (e, i))
        {
            ol.links[j].connections.remove(pos);
        }
    }
    if let Some(mut l) = world.get_mut::<Links>(e) {
        l.links[i].connections.clear();
    }
}

/// port: EntityLinkEx.AddLinks — one fresh link per socket, appended.
#[crate::probe::hit]
pub fn add_links(links: &mut Vec<Link>, sockets: &[Socket]) {
    for _ in sockets {
        links.push(Link::default());
    }
}

/// port: EntityLinkEx.FreeLinks — every link cleared and freed; the list emptied.
#[crate::probe::hit]
pub fn free_links(world: &mut World, e: Entity) {
    let n = world.get::<Links>(e).map_or(0, |l| l.links.len());
    for i in 0..n {
        clear(world, e, i);
    }
    if let Some(mut l) = world.get_mut::<Links>(e) {
        l.links.clear();
    }
}

/// A fresh `Links` for `def` built through [`add_links`].
pub fn links_for(def: Arc<BlockDef>) -> Links {
    let mut links = Vec::new();
    add_links(&mut links, &def.sockets);
    Links { def, links, linked_to_neighbours: false, reach: f32::INFINITY }
}

/// port: Socket_Base.GetSelectPivot — `position + rotation * worldPosition`.
#[crate::probe::hit]
pub fn get_select_pivot(socket: &Socket, p: Pose) -> Vec3 {
    p.position + rotate_managed(p.rotation, socket.position)
}

/// port: Socket_Base.get_ConnectsBuildings — false only for a `CornerSocket`.
#[crate::probe::hit]
pub fn connects_buildings(socket: &Socket) -> bool {
    socket.connects_buildings()
}

/// port: CornerSocket.get_ConnectsBuildings
#[crate::probe::hit]
pub fn corner_connects_buildings() -> bool {
    false
}

/// port: CornerSocket.TestTarget — never a placement target.
#[crate::probe::hit]
pub fn corner_test_target() -> bool {
    false
}

/// port: CornerSocket.CanConnect — compatible, forwards within 2°, select bounds intersecting
/// (`stability::socket::can_connect`'s corner arm).
#[crate::probe::hit]
pub fn corner_can_connect(a: &Socket, pa: Pose, b: &Socket, pb: Pose) -> bool {
    can_connect(a, pa, b, pb)
}

/// port: Socket_Base.IsCompatible — one side male, one side female, same socket class.
#[crate::probe::hit]
pub fn socket_is_compatible(a: &Socket, b: Option<&Socket>) -> bool {
    let Some(b) = b else { return false };
    if !b.male && !a.male {
        return false;
    }
    if !b.female && !a.female {
        return false;
    }
    b.kind.type_tag() == a.kind.type_tag()
}

/// port: Socket_Base.TestTarget — the base class only needs a target socket.
#[crate::probe::hit]
pub fn base_test_target(target_socket: Option<usize>) -> bool {
    target_socket.is_some()
}
