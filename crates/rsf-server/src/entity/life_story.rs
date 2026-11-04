//! `BasePlayer` life story: the rich-presence time category the client is told about and the
//! generic stats.

use bevy_ecs::prelude::*;

use super::network::subscribers_in_order;
use super::player::Player;
use super::{Networkable, rpc};
use crate::net::Outbox;
use rsf_proto::generated::protobuf::PlayerLifeStoryGenericStat as GenericStat;

/// `currentTimeCategory` bit for the wilderness (BasePlayer.UpdateTimeCategory).
const WILDERNESS: i32 = 1;

/// `PlayerLifeStory`, as far as the server tracks it (the death-screen fields: combat::death).
#[derive(Debug, Clone, Default)]
pub struct LifeStory {
    /// The category last sent with UpdateRichPresenceState; `None` = `!hasSentPresenceState`.
    pub sent_category: Option<i32>,
    /// `timeBorn`, sim seconds (the sim has no wall clock for `Epoch.Current`).
    pub born: f32,
    pub total_damage_taken: f32,
    pub total_healing: f32,
    pub killed_players: i32,
    /// The loaded `currentLife` of this life (a sleeper's): saved back under the tracked fields.
    pub loaded: Option<Box<rsf_proto::generated::protobuf::PlayerLifeStory>>,
    /// `genericStats`, in first-added order.
    pub generic_stats: Vec<GenericStat>,
}

/// port: PlayerStatistics.Add's `Stats.Life` part → BasePlayer.LifeStoryGenericStat — adds to
/// `key`'s count, appended on first use; nothing without a life story.
pub fn add_life_stat(world: &mut World, e: Entity, key: &str, value: i32) {
    let Some(mut p) = world.get_mut::<Player>(e) else { return };
    let Some(story) = p.life_story.as_mut() else { return };
    match story.generic_stats.iter_mut().find(|s| s.key.as_deref() == Some(key)) {
        Some(s) => s.value += value,
        None => story.generic_stats.push(GenericStat { key: Some(key.to_owned()), value }),
    }
}

/// port: BasePlayer.UpdateTimeCategory — vanilla re-evaluates every 7-14 s of life
/// (LifeStoryUpdate's countdown starts at 0, so the first run is immediate) and sends on a
/// change or when nothing was sent since LifeStoryStart. M1 has no building privilege,
/// monument bounds, swimming or mounts, so the category is always the wilderness (TODO).
pub fn update_time_category(world: &mut World) {
    for e in subscribers_in_order(world) {
        let Some(id) = world.get::<Networkable>(e).map(|n| n.id) else {
            continue;
        };
        let Some(mut p) = world.get_mut::<Player>(e) else {
            continue;
        };
        let Some(conn) = p.owner else { continue };
        let Some(story) = p.life_story.as_mut() else {
            continue;
        };
        if story.sent_category == Some(WILDERNESS) {
            continue;
        }
        story.sent_category = Some(WILDERNESS);
        let args = WILDERNESS.to_le_bytes().to_vec();
        rpc::client_rpc(
            &mut world.resource_mut::<Outbox>(),
            conn,
            id,
            rpc::UPDATE_RICH_PRESENCE_STATE,
            args,
        );
    }
}
