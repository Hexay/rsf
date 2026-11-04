//! `UserPersistence`'s life stories (vanilla's `player.deaths` database): each user's last ended
//! life, which `PlayerInit` takes as `previousLifeStory`. A user that has one rejoins a new
//! player dead, on its death screen, instead of respawning at once (`ServerMgr.SpawnNewPlayer`).
//! In memory only (no database file); a replay pins the users that died before its window.

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::PlayerLifeStory;

use crate::gather::pins::SpawnPins;

#[derive(Resource, Debug, Default)]
pub struct UserPersistence {
    last_life: HashMap<u64, PlayerLifeStory>,
}

/// port: UserPersistence.AddLifeStory
pub fn add_life_story(world: &mut World, userid: u64, story: PlayerLifeStory) {
    world.get_resource_or_insert_with(UserPersistence::default).last_life.insert(userid, story);
}

/// port: UserPersistence.GetLastLifeStory — or, for a pinned user (`stream_pins`
/// `previous_lives`), a story the recording's server had from before it.
pub fn last_life_story(world: &World, userid: u64) -> Option<PlayerLifeStory> {
    if let Some(s) = world.get_resource::<UserPersistence>().and_then(|p| p.last_life.get(&userid)) {
        return Some(s.clone());
    }
    let pins = &world.get_resource::<SpawnPins>()?.stream;
    pins.died_before(userid)
        .then(|| pins.previous_life_story(userid).unwrap_or_default())
}
