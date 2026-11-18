//! `+rsf.scenario` hooks: `rsf.call <tag> EngineOn|EngineOff` (engine), `BeginMining|StopMining|Init`
//! (arm);`rsf.set <arm> resourceMiningIndex <i>` (RPC_SetResourceTarget's choice, no RPC guard).

use bevy_ecs::prelude::*;

use super::{Arm, Engine, arm};

pub fn call(world: &mut World, e: Entity, method: &str) -> Option<String> {
    let engine = world.get::<Engine>(e).is_some();
    let is_arm = world.get::<Arm>(e).is_some();
    match method {
        "EngineOn" if engine => super::engine_on(world, e),
        "EngineOff" if engine => super::engine_off(world, e),
        "BeginMining" if is_arm => arm::begin_mining(world, e),
        "StopMining" if is_arm => arm::stop_mining(world, e),
        "Init" if is_arm => arm::init(world, e),
        _ => return None,
    }
    Some(String::new())
}

pub fn set(world: &mut World, e: Entity, field: &str, value: &str) -> Option<bool> {
    let mut a = world.get_mut::<Arm>(e).filter(|_| field == "resourceMiningIndex")?;
    let Ok(v) = value.parse::<i32>() else { return Some(false) };
    a.resource_mining_index = v;
    Some(true)
}
