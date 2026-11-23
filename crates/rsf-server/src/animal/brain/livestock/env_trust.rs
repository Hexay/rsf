//! The owner's `TrustEnv` (rsf-ai livestock/trust.rs): player modifiers, the home cupboard's
//! auth and recent group members, teams. Reads only.

use bevy_ecs::prelude::*;
use rsf_ai::livestock::trust::{Player, TrustEnv};

use super::env_owner::{OwnEnv, entity_of};
use super::host::Ls;
use crate::modifiers::{PlayerModifiers, Type};
use crate::privilege::cupboard::Privilege;
use crate::teams::Teams;

impl TrustEnv for OwnEnv<'_> {
    fn has_livestock_handling(&mut self, player: u64) -> Option<bool> {
        let m = self.world.get::<PlayerModifiers>(entity_of(self.world, player)?)?;
        Some(m.get_value(Type::LIVESTOCK_HANDLING, 0.0) > 0.0)
    }
    fn cupboard_authed(&mut self, tc: u64, user_id: u64) -> bool {
        self.privilege(tc).is_some_and(|p| p.is_authed(user_id))
    }
    fn cupboard_recent_group_member(&mut self, tc: u64, user_id: u64) -> bool {
        self.privilege(tc).is_some_and(|p| p.recent.iter().any(|&(u, _)| u == user_id))
    }
    fn has_relationship_manager(&mut self) -> bool {
        self.world.get_resource::<Teams>().is_some()
    }
    fn team_of(&mut self, user_id: u64) -> Option<u64> {
        self.world.get_resource::<Teams>()?.players_team(user_id)
    }
}

impl OwnEnv<'_> {
    fn privilege(&self, tc: u64) -> Option<&Privilege> {
        self.world.get::<Privilege>(entity_of(self.world, tc)?)
    }
}

/// `BasePlayer` as `TrustOf` reads it; None = not a player.
pub fn player(world: &World, id: u64) -> Option<Player> {
    let e = entity_of(world, id)?;
    world.get::<crate::entity::player::Player>(e)?;
    Some(Player { id, user_id: crate::teams::userid(world, e), current_team: crate::teams::current_team(world, e) })
}

impl Ls {
    pub fn trust_of(&mut self, id: u64) -> f32 {
        let (cv, p) = (self.cv(), player(self.world(), id));
        let (o, mut e) = self.owner();
        o.trust_of(&mut e, &cv, p)
    }
}
