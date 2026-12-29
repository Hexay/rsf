//! A bag's team labels (`SleepingBag.UseTeamLabels`, on by default): whose it is, for the deployer and its team.

use bevy_ecs::prelude::*;

use super::bag::Bags;
use crate::entity::NetworkDirty;
use crate::teams::Teams;

/// Whether `viewer` gets the deployer's name and id: the deployer itself or a member of its team.
pub fn labelled(world: &World, deployer: u64, viewer: u64) -> bool {
    let team = || {
        let teams = world.get_resource::<Teams>()?;
        crate::teams::find(world, teams.players_team(deployer)?)
    };
    deployer == viewer || team().is_some_and(|t| t.members.contains(&viewer))
}

/// port: SleepingBag.UpdateMyBags
#[crate::probe::hit]
pub fn update_my_bags(world: &mut World, userid: u64) {
    let bags = world.get_resource::<Bags>().and_then(|b| b.per_player.get(&userid)).cloned();
    for bag in bags.unwrap_or_default() {
        world.entity_mut(bag).insert(NetworkDirty);
    }
}

/// port: SleepingBag.UpdateTeamsBags
#[crate::probe::hit]
pub fn update_teams_bags(world: &mut World, team: u64) {
    let members = crate::teams::find(world, team).map(|t| t.members.clone());
    for id in members.unwrap_or_default() {
        update_my_bags(world, id);
    }
}
