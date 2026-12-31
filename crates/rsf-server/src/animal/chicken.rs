//! Chickens lay eggs (`Rust.Ai.Gen2.Chicken`). `ServerInit` starts
//! `InvokeRandomized(QueueEggDropCheck, 30, 30, 15)`; `CheckEggDrop` lays when
//! `Random.Range(0, 100) > 50` and a connection is within 100 m. The phase and the roll are
//! vanilla's, so a replay pins each egg (`rsf.pins` `animals.eggs`, tools/replay `eggs.rs`).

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

pub const QUEUE_CHECK: &str = "Chicken.QueueEggDropCheck";
/// `CheckEggDrop`'s `HasCloseConnections` radius.
const CONNECTION_RANGE: f32 = 100.0;

/// `EggDefinition` and `EggDropLocalPos`; `None` for a chicken that lays nothing (the tutorial's).
fn egg_fields(world: &World, e: Entity) -> Option<(i32, rsf_physics::Vec3)> {
    let info = crate::deployable::ctx::prefab(world, e).filter(|p| p.is("Chicken"))?;
    let io = info.io.as_ref()?;
    let name = io.get("EggDefinition")?.as_str()?.strip_prefix("item:")?;
    let at = io.get("EggDropLocalPos")?;
    let axis = |k: &str| at.get(k)?.as_f64().map(|v| v as f32);
    let item = world.resource::<crate::truth::ItemDefinitions>().by_name(name)?.itemid;
    Some((item, rsf_physics::v3(axis("x")?, axis("y")?, axis("z")?)))
}

/// port: Chicken.ServerInit — after `base.ServerInit()`.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if egg_fields(world, e).is_some() {
        let every = rsf_ai::animal::chicken::EGG_DROP_FREQUENCY;
        crate::entity::invoke_handler::invoke_randomized(world, e, QUEUE_CHECK, every, every, every * 0.5);
    }
}

/// port: Chicken.CheckEggDrop — with SpawnEgg; a recorded world's eggs are pins ([`spawn_egg`]).
/// TODO(exact): EggWorkQueue runs it in a later `ServerMgr.Update`; ours lays on the invoke itself.
#[crate::probe::hit]
pub fn check_egg_drop(world: &mut World, e: Entity) {
    const SITE: &str = "Chicken.CheckEggDrop";
    if crate::determinism::start::is_recorded(world) {
        return;
    }
    let Some((itemid, local)) = egg_fields(world, e) else { return };
    let roll = crate::rand::range_int(world, SITE, 0, 100);
    crate::rand::end_call(world, SITE);
    let Some(at) = crate::entity::bounds::position(world, e) else { return };
    if roll <= 50 || !crate::entity::close_connections::has_close_connections(world, at.into(), CONNECTION_RANGE) {
        return;
    }
    let pose = crate::math::unity::transform::local(at, crate::entity::bounds::transform_rotation(world, e));
    let point = crate::vehicle::ballista::pose::transform_point(&[pose], local);
    if let Some(item) = crate::item_create::create(world, itemid, 1) {
        drop_at_rest(world, item, point.into(), None);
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
