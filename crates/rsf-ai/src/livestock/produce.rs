//! `Cow`'s milk-ready and `Sheep`'s shear-ready flag (both Reserved9) and their timers' callbacks.
//! The base `LivestockAnimal.ServerInit` runs first ([`super::life`]); the `PersistentTimer`
//! objects (cow id 5, sheep id 6) are the host's, which calls back into these on start/elapse.

use super::sync::SyncQueue;
use super::{Livestock, LivestockEnv};

/// `BaseEntity.Flags.Reserved9`.
pub const PRODUCE_READY: u32 = 0x20000;
pub const MILK_TIMER: u8 = 5;
pub const SHEAR_TIMER: u8 = 6;
/// All four `LivestockFleece.Quadrant` bits.
pub const ALL_SHORN: i32 = 15;

/// port: Rust.Ai.Gen2.Cow.SetMilkReady
pub fn set_milk_ready(env: &mut impl LivestockEnv, ready: bool) {
    env.set_flag_networked(PRODUCE_READY, ready);
}

/// port: Rust.Ai.Gen2.Cow.EnableMilking
pub fn enable_milking(env: &mut impl LivestockEnv) {
    set_milk_ready(env, true);
}

/// port: Rust.Ai.Gen2.Cow.ServerInit — milkTimer's onStarted is `SetMilkReady(false)`.
pub fn cow_server_init(cow: &Livestock, env: &mut impl LivestockEnv) {
    set_milk_ready(env, is_female(cow));
}

/// port: Rust.Ai.Gen2.LivestockAnimal.get_IsFemale
pub fn is_female(a: &Livestock) -> bool {
    !a.is_male
}

/// port: Rust.Ai.Gen2.Sheep.__GetWeaverID
pub fn sheep_weaver_id(property: &str) -> u8 {
    if property == "ShornQuadrants" { 7 } else { u8::MAX }
}

/// `Sheep.__sync_ShornQuadrants`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Fleece {
    pub shorn_quadrants: i32,
}

impl Fleece {
    /// port: Rust.Ai.Gen2.Sheep.set_ShornQuadrants
    pub fn set_shorn_quadrants(&mut self, q: &mut impl SyncQueue, v: i32) {
        if self.shorn_quadrants != v {
            self.shorn_quadrants = v;
            q.queue_sync_var(sheep_weaver_id("ShornQuadrants"));
        }
    }

    /// port: Rust.Ai.Gen2.Sheep.SyncShearReady
    pub fn sync_shear_ready(&self, env: &mut impl LivestockEnv) {
        env.set_flag_networked(PRODUCE_READY, self.shorn_quadrants != ALL_SHORN);
    }

    /// port: Rust.Ai.Gen2.Sheep.EnableShearing
    pub fn enable_shearing<E: LivestockEnv + SyncQueue>(&mut self, env: &mut E) {
        self.set_shorn_quadrants(env, 0);
        self.sync_shear_ready(env);
    }

    /// port: Rust.Ai.Gen2.Sheep.ServerInit — shearTimer's onStarted is `SyncShearReady`.
    pub fn server_init(&self, env: &mut impl LivestockEnv) {
        self.sync_shear_ready(env);
    }
}
