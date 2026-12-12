//! The server's entity stream as prefab instances. A source delivers decoded server packets on
//! a channel: a recorded tap capture (`replay`) or a live `rsf-client` join (`live`). The feed
//! keeps `rsf_client::EntityCache` current and mirrors it into entities (`entities`): each
//! network entity becomes a pending prefab instance named by its prefab id (a StringPool hash
//! of the prefab path, resolved through `manifest.asset`). A live join also drives the local
//! player (`crate::player`).

pub mod agents;
pub mod entities;
mod follow;
pub mod lerp;
pub mod live;
pub mod markers;
pub mod players;
pub mod replay;

use crate::load::receive::receive_loaded_assets;
use crate::physics::EntityColliders;
use bevy::prelude::*;
use crossbeam_channel::Receiver;
use entities::{EntityFeed, apply_entity_packets};
use lerp::position::LerpClock;
use lerp::{PoseUpdates, apply_poses, cycle_lerps};
use markers::{spawn_ground_plane, spawn_markers};
use rsf_net::Packet;
use std::sync::Mutex;

pub enum Source {
    Replay(replay::ReplayOptions),
    /// A session already joining (`live::spawn_live_thread`).
    Live(Receiver<Packet>, live::LiveLink),
}

pub struct EntityStreamPlugin {
    source: Mutex<Option<Source>>,
    /// A grey plane stands in for terrain (no map loaded).
    ground_plane: bool,
}

impl EntityStreamPlugin {
    pub fn new(source: Source, ground_plane: bool) -> Self {
        Self {
            source: Mutex::new(Some(source)),
            ground_plane,
        }
    }
}

impl Plugin for EntityStreamPlugin {
    fn build(&self, app: &mut App) {
        let source = self.source.lock().ok().and_then(|mut s| s.take());
        let (rx, live) = match source {
            Some(Source::Replay(o)) => match replay::spawn_replay_thread(o) {
                Ok(rx) => (rx, None),
                Err(e) => return error!("replay: {e}"),
            },
            Some(Source::Live(rx, link)) => (rx, Some(link)),
            None => return,
        };
        if self.ground_plane {
            app.add_systems(Startup, spawn_ground_plane);
        }
        app.insert_resource(EntityFeed::new(rx))
            .init_resource::<EntityColliders>()
            .init_resource::<PoseUpdates>()
            .init_resource::<LerpClock>()
            .add_systems(Startup, spawn_markers)
            .add_systems(
                Update,
                (apply_entity_packets, apply_poses, cycle_lerps)
                    .chain()
                    .before(receive_loaded_assets),
            );
        match live {
            Some(link) => {
                app.insert_resource(LiveSession(link));
            }
            None => {
                app.add_systems(
                    Update,
                    follow::follow_own_player
                        .after(apply_entity_packets)
                        .before(receive_loaded_assets),
                );
            }
        }
    }
}

/// The live session's link, present only with `--connect`.
#[derive(Resource, Clone)]
pub struct LiveSession(pub live::LiveLink);
