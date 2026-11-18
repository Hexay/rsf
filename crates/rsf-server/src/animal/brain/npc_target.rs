//! OnNpcTarget for the Gen2 senses: Oxide's IOnNpcTarget at the end of `SenseComponent.CanTarget`
//! (after the player checks, before `Observer`); non-null = it cannot target. rsf-ai's `can_target`
//! is pure, so the host asks the plugins first, for the ids a sense pass is about to test that
//! pass the rest of `CanTarget`, and the answers reach it as [`Facts::plugin_refused`] (kept on the
//! brain's entity until asked again).

use bevy_ecs::prelude::*;
use rsf_ai::senses::{Facts, Senses};
use rsf_ai::vision::SightWorld;
use rsf_plugins::{Hook, subscribed};

use super::Ai;
use super::sight::ServerSight;
use crate::entity::{NetId, NetIndex};

/// The ids a plugin's OnNpcTarget refused this brain at their last ask.
#[derive(Component, Debug, Default)]
pub struct Refused(Vec<u64>);

/// Whether `me`'s last ask about `id` was refused.
pub fn refused(world: &World, me: Entity, id: u64) -> bool {
    world.get::<Refused>(me).is_some_and(|r| r.0.contains(&id))
}

/// Asks OnNpcTarget(me, id) for each of `ids` the senses could otherwise target.
pub fn ask(world: &mut World, ai: &Ai, me: Entity, senses: &Senses, ids: impl IntoIterator<Item = u64>, now: f64) {
    if !subscribed(Hook::OnNpcTarget) {
        return;
    }
    for id in ids {
        let Some(f) = ServerSight::new(world, ai).facts(id) else { continue };
        let open = Facts { plugin_refused: false, ..f };
        if !senses.can_target(Some(&open), now) {
            continue;
        }
        let Some(&target) = world.resource::<NetIndex>().0.get(&NetId(id)) else { continue };
        let no = crate::plugins::combat_hooks::npc_target(world, me, target);
        let mut r = world.get_mut::<Refused>(me).map(|r| std::mem::take(&mut r.into_inner().0)).unwrap_or_default();
        r.retain(|&x| x != id);
        if no {
            r.push(id);
        }
        world.entity_mut(me).insert(Refused(r));
    }
}
