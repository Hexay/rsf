//! Chickens lay eggs (`Rust.Ai.Gen2.Chicken`). `ServerInit` starts
//! `InvokeRandomized(QueueEggDropCheck, 30, 30, 15)`; `CheckEggDrop` lays when
//! `Random.Range(0, 100) > 50` and a connection is within 100 m. The phase and the roll are
//! vanilla's, so a replay pins each egg (`rsf.pins` `animals.eggs`, tools/replay `eggs.rs`); the
//! live invoke is not ported.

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
}

fn vec3(a: [f32; 3]) -> Vec3 {
    Vec3::new(a[0], a[1], a[2])
}

/// port: Chicken.SpawnEgg — `ItemManager.Create(EggDefinition, 1).DropAtRest(point)`.
pub fn spawn_egg(world: &mut World, pin: &EggPin) {
    let Some(item) = crate::item_create::create(world, pin.itemid, 1) else {
        tracing::warn!("pins: egg item {} unknown", pin.itemid);
        return;
    };
    drop_at_rest(world, item, vec3(pin.pos), Some(vec3(pin.rest)));
}
