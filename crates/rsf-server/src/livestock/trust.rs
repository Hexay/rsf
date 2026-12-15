//! A player's trust with a livestock animal (`LivestockAnimal.TrustOf`), from its acquaintances
//! (`familiarity`). Not ported: `IsSoreAt`'s remembered aggressors, the cupboard's
//! `recentGroupMembers`, `HandlingCreditFor` (no player modifiers).

use bevy_ecs::prelude::*;

use super::husbandry::trust;
use crate::entity::{NetId, NetIndex};

/// `Livestock.trustFloor`: a housemate's (home cupboard or team) partial credit.
const TRUST_FLOOR: f32 = 60.0;

/// port: Rust.Ai.Gen2.LivestockAnimal.TrustOf — the stored seconds, or a housemate's floor
/// (`HousemateCreditFor`: authed on the home cupboard, or teamed with a bonded acquaintance).
#[crate::probe::hit]
pub fn trust_of(world: &World, player: Entity, e: Entity) -> f32 {
    let acquaintances = super::familiarity::acquaintances(world, e);
    let userid = crate::teams::userid(world, player);
    let stored = acquaintances.iter().find(|a| a.user_id == userid && userid != 0).map_or(0.0, |a| a.seconds);
    if acquaintances.is_empty() {
        return stored;
    }
    let home_tc = super::sync::of(world, e).home_tc;
    let cupboard = world.resource::<NetIndex>().0.get(&NetId(home_tc)).and_then(|&c| world.get::<crate::privilege::cupboard::Privilege>(c));
    let team = crate::teams::current_team(world, player);
    let teams = world.get_resource::<crate::teams::Teams>();
    let lead = trust(world)[2];
    let teamed = team != 0
        && acquaintances
            .iter()
            .any(|a| a.user_id != 0 && a.seconds >= lead && teams.and_then(|t| t.players_team(a.user_id)) == Some(team));
    let housemate = cupboard.is_some_and(|c| c.is_authed(userid)) || teamed;
    stored.max(if housemate { TRUST_FLOOR } else { 0.0 })
}

/// port: Rust.Ai.Gen2.LivestockAnimal.TrustsToHandle — `TrustOf ≥ Livestock.trustToLead`.
#[crate::probe::hit]
pub fn trusts_to_handle(world: &World, player: Entity, e: Entity) -> bool {
    trust_of(world, player, e) >= trust(world)[2]
}
