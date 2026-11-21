//! `Chicken`'s egg drop: a randomized invoke queues a work-queue check that lays an egg half the
//! time when a player is connected nearby.

use crate::math::V3;

/// The prefab's `EggDropFrequency` default.
pub const EGG_DROP_FREQUENCY: f32 = 30.0;

pub trait ChickenEnv {
    fn is_server(&self) -> bool;
    /// `EggDefinition != null`.
    fn has_egg_definition(&self) -> bool;
    /// `InvokeRandomized(QueueEggDropCheck, delay, repeat, variance)`.
    fn invoke_randomized_egg_check(&mut self, delay: f32, repeat: f32, variance: f32);
    /// `EggWorkQueue.Add(this)`.
    fn queue_egg_work(&mut self);
    /// `UnityEngine.Random.Range(min, max)` (int) at `site`.
    fn draw_int(&mut self, site: &'static str, min: i32, max: i32) -> i32;
    /// `base.transform` (None = destroyed).
    fn position(&mut self) -> Option<V3>;
    /// `BaseNetworkable.HasCloseConnections(position, radius)`.
    fn has_close_connections(&mut self, position: V3, radius: f32) -> bool;
    /// `SpawnEgg()`: `ItemManager.Create(EggDefinition, 1).DropAtRest(TransformPoint(EggDropLocalPos))`.
    fn spawn_egg(&mut self);
    /// `ObjectWorkQueue.ShouldAdd(entity)` (the base's) and `entity.IsValid()`.
    fn base_should_add(&mut self) -> bool;
    fn is_valid(&mut self) -> bool;
}

/// port: Rust.Ai.Gen2.Chicken.ServerInit — after `base.ServerInit()`.
pub fn server_init(env: &mut impl ChickenEnv, egg_drop_frequency: f32) {
    if env.has_egg_definition() {
        env.invoke_randomized_egg_check(egg_drop_frequency, egg_drop_frequency, egg_drop_frequency * 0.5);
    }
}

/// port: Rust.Ai.Gen2.Chicken.QueueEggDropCheck
pub fn queue_egg_drop_check(env: &mut impl ChickenEnv) {
    env.queue_egg_work();
}

/// port: Rust.Ai.Gen2.Chicken.CheckEggDrop
pub fn check_egg_drop(env: &mut impl ChickenEnv) {
    if !env.is_server() || env.draw_int("Rust.Ai.Gen2.Chicken.CheckEggDrop", 0, 100) <= 50 {
        return;
    }
    let Some(p) = env.position() else { return };
    if env.has_close_connections(p, 100.0) {
        env.spawn_egg();
    }
}

/// port: Rust.Ai.Gen2.Chicken+EggDropWorkQueue.ShouldAdd
pub fn should_add(env: &mut impl ChickenEnv) -> bool {
    env.base_should_add() && env.is_valid()
}

/// port: Rust.Ai.Gen2.Chicken+EggDropWorkQueue.RunJob
pub fn run_job(env: &mut impl ChickenEnv) {
    if should_add(env) {
        check_egg_drop(env);
    }
}
