//! Who is on a finished `PlayerBoat`, and its power-down once nobody is (PlayerBoat.cs:652-716, 1370-1426).
//! Who stands on it: the players in its blocks' triggers (`parent::boat_triggers`).

use bevy_ecs::prelude::*;

use crate::base::flags::{ON, RESERVED17};
use crate::conn::convars;
use crate::deployable::{Timer, ctx, sail};
use crate::entity::invoke_handler::invoke_randomized;
use crate::entity::invoke_lockstep::on_handler;
use crate::entity::net_cached::with_query;
use crate::entity::networkable_port::NetChildren;
use crate::entity::player::Player;

pub const CHECK_FOR_PLAYERS_ABOARD: &str = "PlayerBoat.CheckForPlayersAboard";

/// `PlayerBoat.AboardPlayerCheckInterval` (server var, default).
const INTERVAL: f32 = 2.0;
const RANDOM: f32 = INTERVAL * 0.1;

/// `ServerInit`'s `InvokeRandomized`; without lockstep's handler, on ours' clock. A loaded boat's row under the handler
/// is `determinism::start_list`'s.
pub fn schedule(world: &mut World, boat: Entity) {
    if !on_handler(world) {
        ctx::invoke(world, boat, Timer::BoatCheckForPlayersAboard, 0.0);
    } else if !world.contains_resource::<crate::stability::LoadingSave>() {
        invoke_randomized(world, boat, CHECK_FOR_PLAYERS_ABOARD, 0.0, INTERVAL, RANDOM);
    }
}

/// [`Timer::BoatCheckForPlayersAboard`]. Gotcha: a boot arms it before lockstep's handler exists, which then owns it.
pub fn run_timer(world: &mut World, boat: Entity) {
    if on_handler(world) {
        return;
    }
    let jitter = crate::rand::range(world, CHECK_FOR_PLAYERS_ABOARD, -RANDOM, RANDOM);
    ctx::invoke(world, boat, Timer::BoatCheckForPlayersAboard, INTERVAL + jitter);
    check_for_players_aboard(world, boat);
}

pub fn run_method(world: &mut World, e: Entity, method: &str) -> bool {
    if method != CHECK_FOR_PLAYERS_ABOARD {
        return false;
    }
    check_for_players_aboard(world, e);
    true
}

/// port: PlayerBoat.CheckForPlayersAboard
/// TODO(exact): the grace after a deep sea transition (`TriggerPowerDownGracePeriod`); `cachedPlayersAboard`, which
/// `GetPlayerDamageInitiator` reads.
#[crate::probe::hit]
fn check_for_players_aboard(world: &mut World, boat: Entity) {
    if !any_players_on_boat(world, boat) && convars::flag(world, "playerboat.powerdownonnoplayers", true) && needs_power_down(world, boat) {
        super::player_boat_edit::power_down(world, boat);
    }
}

/// port: PlayerBoat.AnyPlayersOnBoat
#[crate::probe::hit]
pub fn any_players_on_boat(world: &mut World, boat: Entity) -> bool {
    ctx::has(world, boat, RESERVED17) || !get_players_on_boat(world, boat).is_empty()
}

/// port: PlayerBoat.GetPlayersOnBoat — a boat has no seats of its own (`GetMountedPlayers`).
#[crate::probe::hit]
pub fn get_players_on_boat(world: &mut World, boat: Entity) -> Vec<Entity> {
    let mut on: Vec<Entity> = with_query::<(Entity, &Player), (), _>(world, |q, world| {
        q.iter(world).filter(|(_, p)| p.parent_triggers.inside.iter().any(|c| c.host == boat)).map(|(e, _)| e).collect()
    });
    let ways_up: Vec<Entity> = children(world, boat, |w, c| ["SmallRamp", "Plank", "BaseLadder"].iter().any(|class| ctx::is(w, c, class)));
    for way in ways_up {
        for p in crate::parent::riders_of(world, way) {
            if !on.contains(&p) {
                on.push(p);
            }
        }
    }
    on
}

fn children(world: &World, boat: Entity, f: impl Fn(&World, Entity) -> bool) -> Vec<Entity> {
    world.get::<NetChildren>(boat).map_or(&[][..], |c| &c.0).iter().copied().filter(|&c| f(world, c)).collect()
}

/// port: PlayerBoat.NeedsPowerDown
#[crate::probe::hit]
fn needs_power_down(world: &World, boat: Entity) -> bool {
    let pulls = |w: &World, c| ctx::is(w, c, sail::CLASS) && !ctx::has(w, c, sail::RAISING) && (ctx::has(w, c, sail::LOWERED) || ctx::has(w, c, sail::LOWERING));
    let runs = |w: &World, c| ctx::is(w, c, "SmallEngine") && ctx::has(w, c, ON);
    !children(world, boat, |w, c| pulls(w, c) || runs(w, c)).is_empty() || super::player_boat_steering::of(world, boat) != 0.0
}
