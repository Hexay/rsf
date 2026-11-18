//! Oxide's hooks in the `RPC_Server` conditionals (BaseEntity.RPC_Server.*.Test, after the null
//! checks): `hook(ent, player, id, debugName[, maxDistance[, checkParent]])`; a plugin's `bool`
//! replaces the test. They fire where `rpc_surface::guards` runs the conditionals, also for ports
//! that test one inline (`guards::test`). Slots: dotnet/RsfHost/InteractHooks.cs.

use bevy_ecs::prelude::*;
use rsf_plugins::{Args, Hook, subscribed};

use super::hooks::call_out;

/// The RPC whose conditional runs.
#[derive(Clone, Copy)]
pub struct Site<'a> {
    pub ent: Entity,
    pub player: Entity,
    pub id: u32,
    pub name: &'a str,
}

fn answer(world: &mut World, hook: Hook, s: Site, max: Option<f32>, check_parent: Option<bool>) -> Option<bool> {
    if !subscribed(hook) {
        return None;
    }
    let ints = [i32::from(max.is_some()), i32::from(check_parent.is_some()), i32::from(check_parent == Some(true))];
    let args = Args { value: u64::from(s.id), text: s.name, position: [max.unwrap_or(0.0), 0.0, 0.0], ints, ..Args::default() };
    call_out(world, hook, s.ent, Some(s.player), args).1
}

/// OnEntityDistanceCheck — MaxDistance.Test.
pub fn distance(world: &mut World, s: Site, max: f32, check_parent: bool) -> Option<bool> {
    answer(world, Hook::OnEntityDistanceCheck, s, Some(max), Some(check_parent))
}

/// OnEntityVisibilityCheck — IsVisible.Test.
pub fn visibility(world: &mut World, s: Site, max: f32) -> Option<bool> {
    answer(world, Hook::OnEntityVisibilityCheck, s, Some(max), None)
}

/// OnEntityFromOwnerCheck — FromOwner.Test.
pub fn from_owner(world: &mut World, s: Site) -> Option<bool> {
    answer(world, Hook::OnEntityFromOwnerCheck, s, None, None)
}
