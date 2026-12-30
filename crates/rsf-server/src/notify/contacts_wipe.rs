//! The commands that wipe contacts; vanilla leaves the mugshot files behind.

use bevy_ecs::prelude::*;

use super::contacts::Contacts;
use crate::console::Arg;
use crate::entity::groups::SubscriberIndex;
use crate::entity::player::Player;

fn caller(world: &World, arg: &Arg) -> Option<Entity> {
    world.resource::<SubscriberIndex>().0.get(&arg.source.connection()?).copied()
}

/// port: RelationshipManager.wipecontacts
#[crate::probe::hit]
pub fn wipecontacts(world: &mut World, arg: &Arg) -> String {
    if let Some(player) = caller(world, arg) {
        let id = world.get::<Player>(player).map_or(0, |p| p.userid);
        let mut contacts = world.get_resource_or_init::<Contacts>();
        if contacts.remove_owner(id) {
            tracing::info!("Wiped contacts for :{id}");
            contacts.mark_dirty(player);
        } else {
            tracing::info!("No contacts for :{id}");
        }
    }
    String::new()
}

/// port: RelationshipManager.wipe_all_contacts
#[crate::probe::hit]
pub fn wipe_all_contacts(world: &mut World, arg: &Arg) -> String {
    if caller(world, arg).is_none() {
        return String::new();
    }
    if arg.full.split_whitespace().next() != Some("confirm") {
        tracing::info!("Please append the word 'confirm' at the end of the console command to execute");
        return String::new();
    }
    let players = crate::admin::active_players(world);
    let mut contacts = world.get_resource_or_init::<Contacts>();
    contacts.clear_owners();
    for player in players {
        contacts.mark_dirty(player);
    }
    tracing::info!("Wiped all contacts.");
    String::new()
}
