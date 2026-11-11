//! `UserPersistence`'s life stories (vanilla's `player.deaths` database): each user's last ended
//! life, which `PlayerInit` takes as `previousLifeStory`. A user that has one rejoins a new
//! player dead, on its death screen, instead of respawning at once (`ServerMgr.SpawnNewPlayer`).
//! In memory only (no database file): a replay pins the users that died before its window, and a
//! loaded save's sleepers bring their `previousLife` (hunt-9 s14: a rejoin dropped it).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::PlayerLifeStory;

use crate::gather::pins::SpawnPins;

#[derive(Resource, Debug, Default)]
pub struct UserPersistence {
    last_life: HashMap<u64, PlayerLifeStory>,
    /// Loaded sleepers' `previousLife`: the story vanilla's database held for them at the save.
    saved: HashMap<u64, PlayerLifeStory>,
}

/// port: UserPersistence.AddLifeStory
#[crate::probe::hit]
pub fn add_life_story(world: &mut World, userid: u64, story: PlayerLifeStory) {
    world.get_resource_or_insert_with(UserPersistence::default).last_life.insert(userid, story);
}

/// A loaded sleeper's `previousLife`, standing in for its row in vanilla's database file.
pub fn add_saved_life_story(world: &mut World, userid: u64, story: PlayerLifeStory) {
    world.get_resource_or_insert_with(UserPersistence::default).saved.insert(userid, story);
}

/// port: UserPersistence.GetLastLifeStory — or, for a pinned user (`stream_pins`
/// `previous_lives`), a story the recording's server had from before it; else the save's.
#[crate::probe::hit]
pub fn last_life_story(world: &World, userid: u64) -> Option<PlayerLifeStory> {
    let persisted = world.get_resource::<UserPersistence>();
    if let Some(s) = persisted.and_then(|p| p.last_life.get(&userid)) {
        return Some(s.clone());
    }
    if let Some(pins) = world.get_resource::<SpawnPins>().map(|p| &p.stream)
        && pins.died_before(userid)
    {
        return Some(pins.previous_life_story(userid).unwrap_or_default());
    }
    persisted.and_then(|p| p.saved.get(&userid)).cloned()
}
