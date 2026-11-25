//! `NpcFireManager`'s server call points: OnFire flag changes and open-flame ovens add / remove,
//! BaseEntity.DoServerDestroy removes, TransformChanged and the burning weapons move, client
//! signals note fire melee. The manager lives with the others (hazards.rs).

use bevy_ecs::prelude::*;

use super::hazards::{self, WorldHazards};
use crate::entity::Networkable;

fn id_of(world: &World, e: Entity) -> Option<u64> {
    world.get::<Networkable>(e).map(|n| n.id.0)
}

/// `NpcFireManager.Instance.Add(this)`.
pub fn add(world: &mut World, e: Entity) {
    let Some(id) = id_of(world, e) else { return };
    hazards::with(world, |m, w| m.fire.add(&mut WorldHazards(w), id));
}

/// `NpcFireManager.Instance.Remove(this)`.
pub fn remove(world: &mut World, e: Entity) {
    let Some(id) = id_of(world, e) else { return };
    hazards::with(world, |m, _| m.fire.remove(id));
}

/// `NpcFireManager.Instance.Move(this)`.
pub fn move_entity(world: &mut World, e: Entity) {
    let Some(id) = id_of(world, e) else { return };
    hazards::with(world, |m, w| m.fire.move_entity(&mut WorldHazards(w), id));
}

/// At `Ai`'s insert: the fires already lit, in net id order (`food::seed`'s): BaseEntity.Load's
/// OnFlagsChanged adds every OnFire entity, then BaseOven.PostServerLoad's StartCooking every
/// open flame it started (in the cook queue).
pub(super) fn seed(world: &mut World) {
    let mut es: Vec<(u64, Entity)> = world.query::<(Entity, &Networkable)>().iter(world).map(|(e, n)| (n.id.0, e)).collect();
    es.sort_unstable();
    let on_fire = |w: &World, e| crate::base::flags::has(w, e, crate::base::flags::ON_FIRE);
    let open_flame = |w: &World, e: Entity| {
        w.get::<crate::base::oven::Oven>(e).is_some_and(|o| o.queued)
            && w.get::<Networkable>(e).and_then(|n| w.resource::<crate::truth::Prefabs>().get(n.prefab_id)).and_then(|p| p.fields.base.oven.as_ref()).is_some_and(|o| o.has_open_flame)
    };
    let lit: Vec<Entity> = es.iter().map(|&(_, e)| e).filter(|&e| on_fire(world, e)).collect();
    let cooking: Vec<Entity> = es.iter().map(|&(_, e)| e).filter(|&e| open_flame(world, e)).collect();
    for e in lit.into_iter().chain(cooking) {
        add(world, e);
    }
}

/// BaseEntity.OnReceivedSignalServer's `NpcFireManager.OnReceivedSignalServer(this, signal, arg)`.
pub fn on_received_signal_server(world: &mut World, e: Entity, signal: i32) {
    let Some(id) = id_of(world, e) else { return };
    let held_owner = crate::entity::held::is_held_entity(world, e)
        .then(|| crate::entity::held_port::get_owner_player(world, e).and_then(|p| id_of(world, p)));
    let player_held = world
        .get::<crate::entity::player::Player>(e)
        .map(|_| crate::entity::player_held::get_held_entity(world, e).and_then(|h| id_of(world, h)));
    hazards::with(world, |m, w| m.fire.on_received_signal_server(&mut WorldHazards(w), id, signal, held_owner, player_held));
}
