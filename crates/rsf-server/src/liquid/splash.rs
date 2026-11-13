//! `WaterBall.DoSplash`: a landed ball's (or a water gun's) liquid shared among the `ISplashable`s
//! around it. Ported splashables: players (`BasePlayer.DoSplash`: wetness), fireballs
//! (`FireBall.DoSplash`: wetness towards `waterToExtinguish`) and planters (`PlanterBox.DoSplash`,
//! rsf-farm). TODO: ovens, candles, torches, sprinklers, pools, bees, siege/dud explosives.

use bevy_ecs::prelude::*;
use rsf_farm::planter::Water;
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
/// `DoSplash`'s planter line-of-sight mask.
const PLANTER_LOS_MASK: i32 = 136_314_880;

#[derive(Clone, Copy)]
enum Splashable {
    Player,
    Fire,
    Planter(u64),
}

fn is_liquid(world: &World, itemid: i32, names: &[&str]) -> bool {
    let defs = world.resource::<ItemDefinitions>();
    names.iter().any(|n| defs.by_name(n).is_some_and(|d| d.itemid == itemid))
}

/// `WaterTypes` of the splashed item: anything but salt or radioactive water waters as fresh.
fn water_type(world: &World, itemid: i32) -> Water {
    if is_liquid(world, itemid, &["water.salt"]) {
        Water::Salt
    } else if is_liquid(world, itemid, &["water.radioactive"]) {
        Water::Radioactive
    } else {
        Water::Fresh
    }
}

/// [`water_type`] of a liquid's shortname.
fn water_of(short: &str) -> Water {
    match short {
        "water.salt" => Water::Salt,
        "water.radioactive" => Water::Radioactive,
        _ => Water::Fresh,
    }
}

/// `PlanterBox.WantsSplash` for a sprinkler's liquid.
pub fn planter_wants(world: &World, id: u64, liquid: &str) -> bool {
    world.get_resource::<crate::farming::Farming>().is_some_and(|f| rsf_farm::planter::wants_splash(&f.0, id, water_of(liquid)))
}

/// `PlanterBox.DoSplash` for a sprinkler's liquid: the amount taken.
pub fn planter_splash(world: &mut World, id: u64, liquid: &str, amount: i32) -> i32 {
    crate::farming::with_farm(world, |fm, env| rsf_farm::planter::do_splash(fm, env, id, water_of(liquid), amount)).unwrap_or(0)
}

fn splashable(world: &World, e: Entity) -> Option<Splashable> {
    if world.get::<Player>(e).is_some() {
        return Some(Splashable::Player);
    }
    if world.get::<FireBall>(e).is_some() {
        return Some(Splashable::Fire);
    }
    let id = crate::farming::net_id(world, e)?;
    let farm = world.get_resource::<crate::farming::Farming>()?;
    farm.0.planters.contains_key(&id).then_some(Splashable::Planter(id))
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

fn wants(world: &World, e: Entity, s: Splashable, itemid: i32) -> bool {
    match s {
        Splashable::Player => player_wants(world, e, itemid),
        Splashable::Fire => true,
        Splashable::Planter(id) => world
            .get_resource::<crate::farming::Farming>()
            .is_some_and(|f| rsf_farm::planter::wants_splash(&f.0, id, water_type(world, itemid))),
    }
}

fn splash(world: &mut World, e: Entity, s: Splashable, itemid: i32, amount: i32, fun: bool) -> i32 {
    match s {
        // port: BasePlayer.DoSplashFunWater — only CheckWaterRadiation. TODO: ApplyRadiation.
        Splashable::Player if fun => amount,
        Splashable::Player => player_splash(world, e, itemid, amount),
        Splashable::Fire => {
            world.entity_mut(e).entry::<FireWetness>().or_default().get_mut().0 += amount;
            amount
        }
        Splashable::Planter(id) => {
            let water = water_type(world, itemid);
            crate::farming::with_farm(world, |fm, env| rsf_farm::planter::do_splash(fm, env, id, water, amount))
                .unwrap_or(0)
        }
    }
}

/// Whether a fireball's splashed water is past `waterToExtinguish` (its `Think` then goes out).
pub fn soaked(world: &World, e: Entity, water_to_extinguish: i32) -> bool {
    world.get::<FireWetness>(e).is_some_and(|w| w.0 > water_to_extinguish)
}

/// port: WaterBall.DoSplash — up to three rounds, each sharing what is left equally (truncated:
/// vanilla ceils an int quotient) among the splashables that want it, in `Vis.Entities` order; a
/// planter takes part only in line of sight from 1 m above it, and once one has, players still
/// count in the share but get nothing (that round and later ones). No ownership check. True when
/// any was taken.
#[crate::probe::hit]
pub fn do_splash(world: &mut World, at: PVec3, radius: f32, itemid: i32, amount: i32) -> bool {
    splash_all(world, at, radius, itemid, amount, false)
}

/// `WaterBall.DoSplash(…, funWater: true)` (water guns): players take `DoSplashFunWater`.
pub fn do_splash_fun(world: &mut World, at: PVec3, radius: f32, itemid: i32, amount: i32) -> bool {
    splash_all(world, at, radius, itemid, amount, true)
}

fn splash_all(world: &mut World, at: PVec3, radius: f32, itemid: i32, mut amount: i32, fun: bool) -> bool {
    let start = amount;
    let around: Vec<(Entity, Splashable)> = crate::weapons::explosive::radius::vis_entities(world, at, radius, SPLASH_MASK)
        .into_iter()
        .filter_map(|e| splashable(world, e).map(|s| (e, s)))
        .collect();
    let mut planter_seen = false;
    for _ in 0..3 {
        if amount <= 0 {
            break;
        }
        let mut takers = Vec::new();
        for &(e, s) in &around {
            if !wants(world, e, s, itemid) {
                continue;
            }
            if let Splashable::Planter(_) = s {
                let from = crate::entity::bounds::world_frame(world, e).0 + PVec3::UP;
                let game = world.resource::<crate::physics::Physics>().game();
                if !game.line_of_sight(from, at, PLANTER_LOS_MASK, 0.0, 0.0, None) {
                    continue;
                }
                planter_seen = true;
            }
            takers.push((e, s));
        }
        if takers.is_empty() {
            break;
        }
        let share = amount / takers.len() as i32;
        for (e, s) in takers {
            if planter_seen && matches!(s, Splashable::Player) {
                continue;
            }
            amount -= splash(world, e, s, itemid, amount.min(share), fun);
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
