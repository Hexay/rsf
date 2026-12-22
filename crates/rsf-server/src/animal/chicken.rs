//! Chickens lay eggs (`Rust.Ai.Gen2.Chicken`). `ServerInit` starts
//! `InvokeRandomized(QueueEggDropCheck, 30, 30, 15)`; `CheckEggDrop` lays when
//! `Random.Range(0, 100) > 50` and a connection is within 100 m. The phase and the roll are
//! vanilla's, so a replay pins each egg (`rsf.pins` `animals.eggs`, tools/replay `eggs.rs`).
//! TODO(exact): lockstep's invoke is cadence only: EggWorkQueue's CheckEggDrop roll and egg aren't run live.

use serde::Deserialize;

use bevy_ecs::prelude::*;

use crate::entity::world_item::drop_at_rest;
use crate::math::Vec3;

/// An egg the recording's chicken laid, seconds on the pins' clock.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct EggPin {
    pub t: f64,
    pub itemid: i32,
    /// `transform.TransformPoint(EggDropLocalPos)`.
    pub pos: [f32; 3],
    /// Where vanilla's `SettleOnGround` left it.
    pub rest: [f32; 3],
    /// Vanilla's item uid (0: unknown); its world item took the next id.
    #[serde(default)]
    pub uid: u64,
}

fn vec3(a: [f32; 3]) -> Vec3 {
    Vec3::new(a[0], a[1], a[2])
}

/// port: Chicken.ServerInit — after `base.ServerInit()`.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if crate::entity::trigger_subclass_port::prefab_is(world, e, "Chicken") {
        let every = rsf_ai::animal::chicken::EGG_DROP_FREQUENCY;
        crate::entity::invoke_handler::invoke_randomized(world, e, "Chicken.QueueEggDropCheck", every, every, every * 0.5);
    }
}

/// port: Chicken.SpawnEgg —`ItemManager.Create(EggDefinition, 1).DropAtRest(point)`. The item
/// takes vanilla's uid when ours' counter has not passed it; otherwise vanilla's spoil jobs on
/// that uid are redirected to ours' egg.
#[crate::probe::hit]
pub fn spawn_egg(world: &mut World, pin: &EggPin) {
    world.resource_mut::<crate::entity::NetIds>().take_next_as(pin.uid);
    let Some(item) = crate::item_create::create(world, pin.itemid, 1) else {
        tracing::warn!("pins: egg item {} unknown", pin.itemid);
        return;
    };
    crate::clocks::alias_spoil(world, pin.uid, item.uid);
    drop_at_rest(world, item, vec3(pin.pos), Some(vec3(pin.rest)));
}
