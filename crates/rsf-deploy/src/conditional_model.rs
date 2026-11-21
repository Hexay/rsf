//! A building block's conditional models: which of its skin's `ConditionalModel`s pass their
//! tests, as the bitmask `BuildingBlock.modelState` the client builds from.

use crate::env::{Env, traced};

/// The building block fields the conditional-model ports read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Block {
    pub id: u64,
    /// `name` (the GameObject's, for the log line).
    pub name: String,
    /// `modelState`
    pub model_state: u64,
}

pub trait ConditionalEnv: Env {
    /// `PrefabAttribute.server.FindAll<ConditionalModel>(skin).Length`.
    fn conditional_model_count(&mut self, skin: u32) -> usize;
    /// `FindAll<ConditionalModel>(skin)[i].RunTests(block)`.
    fn run_tests(&mut self, skin: u32, i: usize, block: &Block) -> bool;
    /// `Debug.LogError(msg)`.
    fn log_error(&mut self, _msg: &str) {}
    /// `GlobalNetworkHandler.server?.TrySendNetworkUpdate(block)`.
    fn global_try_send_network_update(&mut self, _block: u64) {}
}

const MAX_MODELS: usize = 64;

impl crate::env::Ret for u64 {
    fn ret(&self) -> Option<serde_json::Value> {
        Some(serde_json::Value::from(*self))
    }
}

/// port: ConstructionSkin.DetermineConditionalModelState — bit i = model i's tests pass (first 64).
pub fn determine_conditional_model_state(env: &mut dyn ConditionalEnv, skin: u32, block: &Block) -> u64 {
    traced(env, "ConstructionSkin.DetermineConditionalModelState", block.id, &[], |env| {
        let n = env.conditional_model_count(skin);
        if n > MAX_MODELS {
            env.log_error(&format!("Too many ConditionalModels on {}! Maximum supported is 64", block.name));
        }
        let mut state = 0u64;
        for i in 0..n.min(MAX_MODELS) {
            if env.run_tests(skin, i, block) {
                state |= 1u64 << i;
            }
        }
        state
    })
}

/// port: BuildingBlock.SetConditionalModel
pub fn set_conditional_model(env: &mut dyn ConditionalEnv, block: &mut Block, state: u64) {
    traced(env, "BuildingBlock.SetConditionalModel", block.id, &[], |env| {
        if state != block.model_state {
            block.model_state = state;
            env.global_try_send_network_update(block.id);
        }
    })
}

/// port: BuildingBlock.GetConditionalModel
pub fn get_conditional_model(block: &Block, index: i32) -> bool {
    // C#'s long shift masks the count to 6 bits.
    block.model_state & (1u64 << (index & 63)) != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct T {
        n: usize,
        pass: Vec<usize>,
        errors: Vec<String>,
        sends: u32,
    }

    impl Env for T {
        fn can_build(&mut self, _: u64) -> bool {
            false
        }
    }

    impl ConditionalEnv for T {
        fn conditional_model_count(&mut self, _: u32) -> usize {
            self.n
        }
        fn run_tests(&mut self, _: u32, i: usize, _: &Block) -> bool {
            self.pass.contains(&i)
        }
        fn log_error(&mut self, m: &str) {
            self.errors.push(m.to_owned());
        }
        fn global_try_send_network_update(&mut self, _: u64) {
            self.sends += 1;
        }
    }

    #[test]
    fn mask_of_passing_models() {
        let mut env = T { n: 4, pass: vec![0, 3], ..T::default() };
        let b = Block::default();
        assert_eq!(determine_conditional_model_state(&mut env, 1, &b), 0b1001);
        assert!(env.errors.is_empty());
    }

    #[test]
    fn past_64_logs_and_caps() {
        let mut env = T { n: 70, pass: vec![63, 65], ..T::default() };
        let b = Block { name: "wall".into(), ..Block::default() };
        assert_eq!(determine_conditional_model_state(&mut env, 1, &b), 1u64 << 63);
        assert_eq!(env.errors, ["Too many ConditionalModels on wall! Maximum supported is 64"]);
    }

    #[test]
    fn set_sends_only_on_change() {
        let mut env = T::default();
        let mut b = Block::default();
        set_conditional_model(&mut env, &mut b, 0);
        set_conditional_model(&mut env, &mut b, 5);
        assert_eq!((b.model_state, env.sends), (5, 1));
        assert!(get_conditional_model(&b, 2));
    }
}
