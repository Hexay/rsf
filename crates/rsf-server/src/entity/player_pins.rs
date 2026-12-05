//! A recording's player state from before its window (`rsf.pins` `player_view_angles`,
//! `player_missions`; tools/replay player_state.rs): what vanilla's players carried in from
//! earlier sessions that neither the save nor ours' replay of the window sets.
//! - viewAngles: a player's last tick before the window. GetNetworkRotation sends it, so a saved
//!   player's snapshots carry it until its first tick in the window.
//! - PlayerState.missions: `playerStateManager` (per userid: an MRU cache over the UserPersistance
//!   DB, not captured) holds them from an earlier session's EnterGame; BasePlayer.Save sends the
//!   cached ones to their owner from PlayerInit on.

use std::collections::HashMap;

use base64::Engine;
use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::Missions;
use serde::{Deserialize, Deserializer};

use super::player::Player;
use crate::math::Vec3;

#[derive(Deserialize, Debug, Clone, Default)]
pub struct PlayerStatePins {
    /// Player uid → `baseEntity.rot` of its first snapshot in the capture.
    #[serde(default, rename = "player_view_angles", deserialize_with = "by_id")]
    view_angles: HashMap<u64, [f32; 3]>,
    /// userid → its first owner snapshot's `missions`, when that one, before EnterGame, had them.
    #[serde(default, rename = "player_missions", deserialize_with = "missions")]
    missions: HashMap<u64, Missions>,
}

// Gotcha: under Full's #[serde(flatten)] JSON keys stay strings (see entity::warm_cache).
fn by_id<'de, D: Deserializer<'de>>(d: D) -> Result<HashMap<u64, [f32; 3]>, D::Error> {
    HashMap::<String, [f32; 3]>::deserialize(d)?
        .into_iter()
        .map(|(k, v)| Ok((k.parse::<u64>().map_err(serde::de::Error::custom)?, v)))
        .collect()
}

fn missions<'de, D: Deserializer<'de>>(d: D) -> Result<HashMap<u64, Missions>, D::Error> {
    HashMap::<String, String>::deserialize(d)?
        .into_iter()
        .map(|(k, b64)| {
            let id = k.parse::<u64>().map_err(serde::de::Error::custom)?;
            let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(serde::de::Error::custom)?;
            let m = Missions::decode(&bytes, rsf_proto::Limits::default()).map_err(serde::de::Error::custom)?;
            Ok((id, m))
        })
        .collect()
}

fn pins(world: &World) -> Option<&PlayerStatePins> {
    world.get_resource::<crate::gather::pins::SpawnPins>().map(|p| &p.players)
}

/// A player's pinned `GetNetworkRotation().eulerAngles` until its first tick turns it: wire only.
/// Gotcha: setting `view_angles` instead moves ours' tick path (the first tick no longer turns),
/// which made 4 of 6 entries FAIL (fix-playersave 4e6b1bd80).
#[derive(Component, Debug, Clone, Copy)]
pub struct PreWindowView(pub Vec3);

/// Startup, after the save loaded: each pinned player's snapshots carry its pinned rotation.
pub fn apply_view_angles(world: &mut World) {
    let Some(view) = pins(world).map(|p| p.view_angles.clone()) else { return };
    let mut set = 0;
    for (uid, [x, y, z]) in view {
        let Some(e) = super::id_pins::pinned_entity(world, uid) else { continue };
        if world.get::<Player>(e).is_some() {
            world.entity_mut(e).insert(PreWindowView(Vec3::new(x, y, z)));
            set += 1;
        }
    }
    tracing::debug!("pins: {set} players' view angles from before the window");
}

/// `PlayerStateManager.GetCached(userID).missions` held from before the window, if pinned.
pub fn cached_missions(world: &World, userid: u64) -> Option<Missions> {
    pins(world)?.missions.get(&userid).cloned()
}
