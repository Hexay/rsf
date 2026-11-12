//! `rsf.call` on traps for `+rsf.scenario` (data/scenarios/traps.txt): the trigger's
//! `ObjectEntered <tag>` / `OnEmpty`, the RPC bodies with a player tag, `Hurt <amount>`.

use bevy_ecs::prelude::*;
use rsf_deploy::traps;

use super::{WorldEnv, landmine_def, model, with_trap};
use crate::deployable::ctx;
use crate::entity::player::Player;

/// `None`: not a trap method (or `e` is no trap). `first`: the first argument's tagged entity.
pub fn call(world: &mut World, e: Entity, method: &str, args: &[String], first: Option<Entity>) -> Option<String> {
    model(world, e)?;
    let player = first.filter(|&p| world.get::<Player>(p).is_some()).map(|p| (ctx::net_id(world, p), ctx::userid(world, p)));
    let def = landmine_def(world, e);
    let done = match method {
        "ObjectEntered" => match first {
            Some(o) => {
                let ent = ctx::net_id(world, o);
                with_trap(world, e, |env, t| traps::object_entered(env, t, ent, player.map(|p| p.1)))
            }
            None => return Some("rsf.call: ObjectEntered <tag>".into()),
        },
        "OnEmpty" => with_trap(world, e, |env, t| traps::on_empty(env, t)),
        "Arm" => with_trap(world, e, |env, t| traps::arm(env, t)),
        "Fire" => with_trap(world, e, |env, t| traps::fire(env, t)),
        "Trigger" => with_trap(world, e, |env, t| traps::trigger(env, t, player)),
        "RPC_Arm" => with_trap(world, e, |env, t| traps::rpc_arm(env, t)),
        "RPC_Disarm" => match player {
            Some(p) => with_trap(world, e, |env, t| traps::rpc_disarm(env, t, p)),
            None => return Some("rsf.call: RPC_Disarm <player>".into()),
        },
        "TryExplode" => with_trap(world, e, |env, t| traps::try_explode(env, t, &def)),
        // Hurt(amount, Generic, attacker: none, useProtection)
        "Hurt" => match args.first().and_then(|a| a.parse::<f32>().ok()) {
            Some(amount) => {
                let id = ctx::net_id(world, e);
                rsf_deploy::traps::TrapEnv::hurt(&mut WorldEnv(world), id, amount);
                Some(())
            }
            None => return Some("rsf.call: Hurt <amount>".into()),
        },
        _ => return None,
    };
    Some(if done.is_some() { String::new() } else { format!("rsf.call: no trap {method}") })
}
