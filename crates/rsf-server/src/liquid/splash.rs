//! `WaterBall.DoSplash`: a landed ball's liquid shared among the `ISplashable`s around it. Ported
//! splashables: players (`BasePlayer.DoSplash`: wetness) and fireballs (`FireBall.DoSplash`:
//! wetness towards `waterToExtinguish`). TODO: planters, ovens, candles, torches, sprinklers,
//! pools, bees, siege/dud explosives (and the planter/explosive line-of-sight rule that spares
//! players).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::entity::player::{Player, flags, life};
use crate::truth::ItemDefinitions;
use crate::weapons::fireball::FireBall;

/// `WaterBall.liquidType` / `waterAmount`, set by `BaseLiquidVessel.DoThrow`.
#[derive(Component, Debug, Clone, Copy)]
pub struct WaterLoad {
    pub itemid: i32,
    pub amount: i32,
}

/// `FireBall.wetness`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct FireWetness(pub i32);

/// `Vis.Entities` mask of `DoSplash`.
const SPLASH_MASK: i32 = 1_220_225_811;
/// `OnCollisionEnter`'s splash radius, and its up-trace mask.
const RADIUS: f32 = 2.5;
const UP_MASK: i32 = 1_084_293_377;

fn is_liquid(world: &World, itemid: i32, names: &[&str]) -> bool {
    let defs = world.resource::<ItemDefinitions>();
    names.iter().any(|n| defs.by_name(n).is_some_and(|d| d.itemid == itemid))
}

/// port: BasePlayer.WantsSplash — awake, alive, and water of any kind (no safe zones yet).
#[crate::probe::hit]
fn player_wants(world: &World, e: Entity, itemid: i32) -> bool {
    let Some(p) = world.get::<Player>(e) else { return false };
    !p.has(flags::SLEEPING)
        && p.lifestate == life::ALIVE
        && is_liquid(world, itemid, &["water", "water.salt", "water.radioactive"])
}

/// port: BasePlayer.DoSplash — fresh or salt water wets an unwaterproofed player by
/// `max(amount / 100, 5)`. TODO: radioactive water's `ApplyRadiation`.
#[crate::probe::hit]
fn player_splash(world: &mut World, e: Entity, itemid: i32, amount: i32) -> i32 {
    if is_liquid(world, itemid, &["water", "water.salt"]) && !crate::metabolism::environment::clothing(world, e).1 {
        crate::metabolism::get_mut(world, e).wetness.add((amount as f32 * 0.01).max(5.0));
    }
    amount
}

/// Whether a fireball's splashed water is past `waterToExtinguish` (its `Think` then goes out).
pub fn soaked(world: &World, e: Entity, water_to_extinguish: i32) -> bool {
    world.get::<FireWetness>(e).is_some_and(|w| w.0 > water_to_extinguish)
}

/// port: WaterBall.DoSplash — up to three rounds, each sharing what is left equally (truncated:
/// vanilla ceils an int quotient) among the splashables that want it, in `Vis.Entities` order; true when any was taken.
#[crate::probe::hit]
pub fn do_splash(world: &mut World, at: PVec3, radius: f32, itemid: i32, mut amount: i32) -> bool {
    let start = amount;
    let around = crate::weapons::explosive::radius::vis_entities(world, at, radius, SPLASH_MASK);
    for _ in 0..3 {
        if amount <= 0 {
            break;
        }
        let takers: Vec<Entity> = around
            .iter()
            .copied()
            .filter(|&e| world.get::<FireBall>(e).is_some() || player_wants(world, e, itemid))
            .collect();
        if takers.is_empty() {
            break;
        }
        let share = amount / takers.len() as i32;
        for e in takers {
            let given = amount.min(share);
            amount -= if world.get::<Player>(e).is_some() {
                player_splash(world, e, itemid, given)
            } else {
                world.entity_mut(e).entry::<FireWetness>().or_default().get_mut().0 += given;
                given
            };
            if amount <= 0 {
                break;
            }
        }
    }
    amount < start
}

/// port: WaterBall.OnCollisionEnter's splash — `DoSplash` 2.5 m wide, raised up to 1.875 m
/// (short of a ceiling) above where it landed.
#[crate::probe::hit]
pub fn on_land(world: &mut World, ball: Entity, landed: PVec3) {
    let Some(load) = world.get::<WaterLoad>(ball).copied() else { return };
    let game = world.resource::<crate::physics::Physics>().game();
    let mut rise = RADIUS * 0.75;
    if let Some(h) = game.trace(landed, PVec3::UP, 0.05, rise, UP_MASK, None) {
        rise = h.distance;
    }
    do_splash(world, landed + rsf_physics::v3(0.0, rise, 0.0), RADIUS, load.itemid, load.amount);
}
