//! The engine side of `rsf_deploy::conditional_model` for one block: its skin's conditional
//! models and their tests.

use bevy_ecs::prelude::*;
use rsf_deploy::conditional_model::{self as port, ConditionalEnv};

use super::conditions;
use super::defs::Model;
use crate::building::Block;

struct CondEnv<'w, 'm> {
    world: &'w mut World,
    e: Entity,
    models: &'m [Model],
}

impl rsf_deploy::env::Env for CondEnv<'_, '_> {
    fn can_build(&mut self, _player: u64) -> bool {
        false
    }
}

impl ConditionalEnv for CondEnv<'_, '_> {
    fn conditional_model_count(&mut self, _skin: u32) -> usize {
        self.models.len()
    }

    fn run_tests(&mut self, _skin: u32, i: usize, _block: &port::Block) -> bool {
        conditions::run_tests(self.world, self.e, self.models, i)
    }
}

/// `SetConditionalModel(currentSkin.DetermineConditionalModelState(this))` for block `e` on skin
/// `skin_id` (`models` its conditional models, none: 0); returns the new `modelState`.
pub fn apply(world: &mut World, e: Entity, skin_id: u32, models: Option<&[Model]>) -> u64 {
    let id = crate::deployable::ctx::net_id(world, e);
    let mut block = port::Block { id, name: String::new(), model_state: world.get::<Block>(e).map_or(0, |b| b.model_state) };
    let mut env = CondEnv { world, e, models: models.unwrap_or(&[]) };
    let state = port::determine_conditional_model_state(&mut env, skin_id, &block);
    port::set_conditional_model(&mut env, &mut block, state);
    if let Some(mut b) = env.world.get_mut::<Block>(e) {
        b.model_state = block.model_state;
    }
    block.model_state
}
