//! The pinned outcomes of the client action being handled, taken from [`SpawnPins`].

use bevy_ecs::prelude::Resource;

use super::pins::SpawnPins;

/// The recording's products for the next `itemcmd "consume"`, consumed; `None` when unpinned.
pub fn take_consume(world: &mut bevy_ecs::world::World) -> Option<Vec<(i32, i32)>> {
    world.get_resource_mut::<SpawnPins>()?.consumes.pop_front()
}

/// The recording's `note.inv` for the client action being handled, when pinned: the coin flips
/// it decided with `UnityEngine.Random` are read off it (see `pinned_win`).
#[derive(Resource, Debug, Clone, Default)]
pub struct ActionGives(Option<Vec<(i32, i32)>>);

impl ActionGives {
    pub fn pinned(&self) -> Option<&[(i32, i32)]> {
        self.0.as_deref()
    }
}

/// A roll that awards `amount` of `itemid` or nothing: won iff the recording gave exactly that
/// in this action; `None` when unpinned.
pub fn pinned_win(gives: Option<&[(i32, i32)]>, itemid: i32, amount: i32) -> Option<bool> {
    gives.map(|g| g.contains(&(itemid, amount)))
}

/// `pinned_win` for the action in flight.
pub fn action_win(world: &bevy_ecs::world::World, itemid: i32, amount: i32) -> Option<bool> {
    pinned_win(world.get_resource::<ActionGives>().and_then(ActionGives::pinned), itemid, amount)
}

/// Starts a client action on `node`: its pinned gives, consumed, become the `ActionGives`.
pub fn begin_action(world: &mut bevy_ecs::world::World, node: u64) {
    let gives = world
        .get_resource_mut::<SpawnPins>()
        .and_then(|mut p| p.gives.get_mut(&node)?.pop_front());
    world.insert_resource(ActionGives(gives));
}

pub fn end_action(world: &mut bevy_ecs::world::World) {
    world.insert_resource(ActionGives(None));
}
