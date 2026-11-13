//! The server's AntiHack env with OnPlayerViolation: `ServerEnv` plus the world, lent for one
//! player's checks while a plugin listens.

use std::cell::RefCell;

use bevy_ecs::prelude::*;
use rsf_antihack::env::{Env, PlayerBelow};
use rsf_antihack::state::AntiHackType;
use rsf_physics::layers::Layer;
use rsf_physics::{Owner, PhysicsWorld, Vec3};

use super::antihack_env::ServerEnv;

struct Hooked<'a> {
    inner: &'a ServerEnv,
    world: RefCell<&'a mut World>,
    player: Entity,
}

/// `f` with `env`, or with `env` + the OnPlayerViolation hook for `player` when a plugin listens.
pub fn with_env<R>(world: &mut World, env: &ServerEnv, player: Entity, f: impl FnOnce(&dyn Env) -> R) -> R {
    if !rsf_plugins::subscribed(rsf_plugins::Hook::OnPlayerViolation) {
        return f(env);
    }
    f(&Hooked { inner: env, world: RefCell::new(world), player })
}

impl Env for Hooked<'_> {
    fn water_valid(&self, world: &PhysicsWorld, pos: Vec3) -> bool {
        self.inner.water_valid(world, pos)
    }

    fn in_elevator(&self, pos: Vec3) -> bool {
        self.inner.in_elevator(pos)
    }

    fn terrain_ignore(&self, pos: Vec3) -> bool {
        self.inner.terrain_ignore(pos)
    }

    fn uses_cast_noclip_checks(&self, owner: Owner) -> bool {
        self.inner.uses_cast_noclip_checks(owner)
    }

    fn collider_excludes(&self, owner: Owner, layer: Layer, layers: i32) -> bool {
        self.inner.collider_excludes(owner, layer, layers)
    }

    fn player_below(&self, owner: Owner) -> PlayerBelow {
        self.inner.player_below(owner)
    }

    fn on_violation(&self, kind: AntiHackType, amount: f32) -> bool {
        crate::plugins::action_hooks::player_violation(&mut self.world.borrow_mut(), self.player, kind as i32, amount)
    }
}
