//! The shaft through entity links: `GetElevatorInDirection` and
//! `EntityLinkBroadcast<Elevator, ConstructionSocket>` over Elevator-type sockets.

use bevy_ecs::prelude::*;

use crate::stability::links::{Links, entity_links};

/// `Elevator.Direction`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
}

/// port: Elevator.GetElevatorInDirection — the first connection of the male (down) or female
/// (up) elevator socket, when it is another floor.
#[crate::probe::hit]
pub fn in_direction(world: &mut World, e: Entity, dir: Dir) -> Option<Entity> {
    let name = match dir {
        Dir::Down => "elevator/sockets/elevator-male",
        Dir::Up => "elevator/sockets/elevator-female",
    };
    entity_links(world, e, true);
    let l = world.get::<Links>(e)?;
    let i = l.def.sockets.iter().position(|s| s.name == name)?;
    let (o, _) = *l.links[i].connections.first()?;
    (o != e && super::is(world, o)).then_some(o)
}

/// port: BaseEntity.EntityLinkBroadcast(Action,Func) (Elevator over Elevator-type ConstructionSockets) — `e`
/// first, then every floor reached, in BFS order.
#[crate::probe::hit]
pub fn broadcast(world: &mut World, e: Entity) -> Vec<Entity> {
    let ty = crate::building::socket_def::socket_type::ELEVATOR;
    let mut seen = vec![e];
    let mut queue = std::collections::VecDeque::from([e]);
    while let Some(x) = queue.pop_front() {
        entity_links(world, x, true);
        let Some(l) = world.get::<Links>(x) else { continue };
        let next: Vec<Entity> = l
            .links
            .iter()
            .enumerate()
            .filter(|(i, _)| l.def.sockets[*i].kind.construction().is_some_and(|c| c.socket_type == ty))
            .flat_map(|(_, link)| link.connections.iter().map(|&(o, _)| o))
            .collect();
        for o in next {
            if !seen.contains(&o) {
                seen.push(o);
                queue.push_back(o);
            }
        }
    }
    seen.retain(|&x| super::is(world, x));
    seen
}
