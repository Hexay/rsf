//! `Sprinkler.SplashableGrid` members besides planters: BaseOven, Candle, DeployableSiegeExplosive,
//! SprayCanSpray, TorchDeployableLightSource. They register on `OnDeployed` or `PostServerLoad` only (a bare `Spawn` never
//! joins the grid), marked [`Registered`]. Not ported: paddling pools, beehives.

use bevy_ecs::prelude::*;

use crate::base::flags::{ON, RESERVED1};
use crate::deployable::ctx;
use crate::deployable::electric::torch_holder;

/// In `Sprinkler.SplashableGrid`.
#[derive(Component, Debug, Clone, Copy)]
pub struct Registered;

const CLASSES: [&str; 5] = ["BaseOven", "Candle", "DeployableSiegeExplosive", "SprayCanSpray", torch_holder::CLASS];

/// The ported `ISplashable` class `e` is, if any.
pub fn class_of(world: &World, e: Entity) -> Option<&'static str> {
    CLASSES.into_iter().find(|c| ctx::is(world, e, c))
}

/// port: BaseOven.OnDeployed,
/// DeployableSiegeExplosive.OnDeployed / PostServerLoad, SprayCanSpray.OnDeployed /
/// PostServerLoad — `Sprinkler.SplashableGrid.RegisterEntity(this)`.
/// port: Candle.OnDeployed
/// port: Candle.PostServerLoad
#[crate::probe::hit]
pub fn register(world: &mut World, e: Entity) {
    if class_of(world, e).is_some() {
        world.entity_mut(e).insert(Registered);
    }
}

/// [`register`] for every restored entity (PostServerLoad).
pub fn post_server_load(world: &mut World) {
    let es: Vec<Entity> = world.query::<Entity>().iter(world).collect();
    for e in es {
        register(world, e);
    }
}

/// port: BaseOven.WantsSplash
/// port: Candle.WantsSplash
/// port: DeployableSiegeExplosive.WantsSplash
/// port: SprayCanSpray.WantsSplash
/// port: TorchDeployableLightSource.WantsSplash
#[crate::probe::hit]
pub fn wants(world: &World, e: Entity, class: &str, amount: i32) -> bool {
    match class {
        "BaseOven" => {
            let by_splash = ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get("disabledBySplash")?.as_bool()).unwrap_or(true);
            ctx::has(world, e, ON) && by_splash
        }
        "Candle" => amount > 1 && ctx::has(world, e, ON),
        "DeployableSiegeExplosive" => ctx::has(world, e, RESERVED1),
        "SprayCanSpray" => amount > 0,
        torch_holder::CLASS => ctx::has(world, e, RESERVED1) && ctx::has(world, e, ON),
        _ => false,
    }
}

/// port: BaseOven.DoSplash — the water used.
/// port: Candle.DoSplash
/// port: DeployableSiegeExplosive.DoSplash
/// port: SprayCanSpray.DoSplash
/// port: TorchDeployableLightSource.DoSplash
#[crate::probe::hit]
pub fn splash(world: &mut World, e: Entity, class: &str, amount: i32) -> i32 {
    match class {
        "BaseOven" => {
            crate::base::oven::stop_cooking(world, e);
            amount.min(200)
        }
        "Candle" if amount > 1 => {
            ctx::set(world, e, ON, false);
            crate::deployable::electric::candle::update_invokes(world, e);
            amount - 1
        }
        "Candle" => amount,
        "DeployableSiegeExplosive" => {
            ctx::set(world, e, RESERVED1, false);
            crate::vehicle::siege_explosive::cancel_fuse(world, e);
            0
        }
        "SprayCanSpray" => {
            crate::entity::kill::kill(world, e);
            1
        }
        torch_holder::CLASS => {
            torch_holder::try_toggle(world, e, false);
            10
        }
        _ => 0,
    }
}
