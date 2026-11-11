//! `rsf.call` on the signs family for `+rsf.scenario` (data/scenarios/signs.txt): the edit checks,
//! `LogEdit`, `ClearContent`, `ShouldNetworkOwnerInfo`, with a tagged player as the argument.

use bevy_ecs::prelude::*;
use rsf_deploy::signs;

use super::{access, state};
use crate::deployable::ctx;

fn reply(b: bool) -> String {
    if b { "True".into() } else { "False".into() }
}

/// `None`: not a signs method.
pub fn call(world: &mut World, e: Entity, method: &str, player: Option<Entity>) -> Option<String> {
    let need = |p: Option<Entity>| p.ok_or_else(|| "rsf.call: no player".to_string());
    Some(match method {
        "CanUpdateSign" => need(player).map_or_else(|m| m, |p| reply(access::can_update(world, p, e))),
        "CanUnlockSign" => need(player).map_or_else(|m| m, |p| reply(access::can_unlock(world, p, e))),
        "CanLockSign" => need(player).map_or_else(|m| m, |p| access::can_lock(world, p, e).map_or("rsf.call: no sign".into(), reply)),
        "LogEdit" => match need(player) {
            Ok(p) => {
                let p = state::player(world, p);
                state::edit(world, e, |env, s| signs::log_edit(env, s, p.id, p.userid));
                String::new()
            }
            Err(m) => m,
        },
        "ClearContent" => {
            if state::edit(world, e, |env, s| signs::clear_content(env, s)) {
                ctx::update(world, e);
            }
            String::new()
        }
        "ShouldNetworkOwnerInfo" => {
            let s = state::current(world, e)?;
            reply(signs::should_network_owner_info(&mut state::WorldEnv(world), &s))
        }
        _ => return None,
    })
}
