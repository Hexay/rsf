//! A recording's player state from before its window (`rsf.pins` `player_view_angles`,
//! `player_missions`; tools/replay player_state.rs): what vanilla's players carried in from
//! earlier sessions that neither the save nor ours' replay of the window sets.
//! - viewAngles: a player's last tick before the window. GetNetworkRotation sends it and its eyes
//!   face it until its first tick in the window turns it (`PreWindowView`).
//! - `accepted_missions` is no such state: the points of the missions accepted in the window.
//! - PlayerState.missions: `playerStateManager` (per userid: an MRU cache over the UserPersistance
//!   DB, not captured) holds them from an earlier session's EnterGame; BasePlayer.Save sends the
//!   cached ones to their owner from PlayerInit on.

use std::collections::{BTreeMap, HashMap, VecDeque};

use base64::Engine;
use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{MapNote, MapNoteList, Missions};
use serde::{Deserialize, Deserializer};

use super::player::Player;
use crate::math::Vec3;

#[derive(Deserialize, Debug, Clone, Default)]
pub struct PlayerStatePins {
    /// Player uid → `baseEntity.rot` of its first snapshot in the capture. Sorted: [`apply_view_angles`]
    /// moves the players to another archetype in this order, and every player query iterates in it.
    #[serde(default, rename = "player_view_angles", deserialize_with = "by_id")]
    view_angles: BTreeMap<u64, [f32; 3]>,
    /// userid → its first owner snapshot's `missions`, when that one, before EnterGame, had them.
    #[serde(default, rename = "player_missions", deserialize_with = "missions")]
    missions: HashMap<u64, Missions>,
    /// userid → its `State.pointsOfInterest` from before the window, as a MapNoteList.
    #[serde(default, rename = "player_points", deserialize_with = "points")]
    points: HashMap<u64, Vec<MapNote>>,
    /// userid → the instances it accepted in the window, in order.
    #[serde(default, rename = "accepted_missions", deserialize_with = "missions")]
    accepted: HashMap<u64, Missions>,
    /// Clan id → member → `lastSeen` in vanilla's first ClanInfo of the clan (string keys, see [`by_id`]).
    #[serde(default)]
    clan_last_seen: HashMap<String, HashMap<String, i64>>,
    /// userid → each `inventory.giveid` of theirs, in order: itemid, vanilla's uid (0: not known).
    #[serde(default, rename = "given_uids_by_user")]
    given_uids: HashMap<String, VecDeque<(i32, u64)>>,
}

/// `userid`'s next `inventory.giveid` made `ours`: vanilla's spoil jobs on the item of the same give are its.
pub fn given(world: &mut World, userid: u64, itemid: i32, ours: Option<u64>) {
    let Some(mut pins) = world.get_resource_mut::<crate::gather::pins::SpawnPins>() else { return };
    let Some((item, vanilla)) = pins.players.given_uids.get_mut(&userid.to_string()).and_then(VecDeque::pop_front) else { return };
    match ours {
        Some(ours) if item == itemid => crate::clocks::alias_spoil(world, vanilla, ours),
        Some(_) => tracing::warn!("pins: user {userid} gave themselves {itemid}, vanilla's give was {item}"),
        None => {}
    }
}

/// `clan_last_seen`, by clan and SteamID.
pub fn clan_last_seen(world: &World) -> Vec<(i64, HashMap<u64, i64>)> {
    let members = |m: &HashMap<String, i64>| m.iter().filter_map(|(k, &t)| Some((k.parse().ok()?, t))).collect();
    let clans = pins(world).map(|p| &p.clan_last_seen).into_iter().flatten();
    clans.filter_map(|(id, m)| Some((id.parse().ok()?, members(m)))).collect()
}

// Gotcha: under Full's #[serde(flatten)] JSON keys stay strings (see entity::warm_cache).
fn by_id<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<u64, [f32; 3]>, D::Error> {
    HashMap::<String, [f32; 3]>::deserialize(d)?
        .into_iter()
        .map(|(k, v)| Ok((k.parse::<u64>().map_err(serde::de::Error::custom)?, v)))
        .collect()
}

fn messages<'de, M: Message, D: Deserializer<'de>>(d: D) -> Result<HashMap<u64, M>, D::Error> {
    HashMap::<String, String>::deserialize(d)?
        .into_iter()
        .map(|(k, b64)| {
            let id = k.parse::<u64>().map_err(serde::de::Error::custom)?;
            let bytes = base64::engine::general_purpose::STANDARD.decode(b64).map_err(serde::de::Error::custom)?;
            let m = M::decode(&bytes, rsf_proto::Limits::default()).map_err(serde::de::Error::custom)?;
            Ok((id, m))
        })
        .collect()
}

fn missions<'de, D: Deserializer<'de>>(d: D) -> Result<HashMap<u64, Missions>, D::Error> {
    messages(d)
}

fn points<'de, D: Deserializer<'de>>(d: D) -> Result<HashMap<u64, Vec<MapNote>>, D::Error> {
    Ok(messages::<MapNoteList, D>(d)?.into_iter().map(|(id, l)| (id, l.notes)).collect())
}

/// The user's pinned points of interest, once.
pub fn take_points(world: &mut World, userid: u64) -> Vec<MapNote> {
    let pins = world.get_resource_mut::<crate::gather::pins::SpawnPins>();
    pins.and_then(|mut p| p.players.points.remove(&userid)).unwrap_or_default()
}

fn pins(world: &World) -> Option<&PlayerStatePins> {
    world.get_resource::<crate::gather::pins::SpawnPins>().map(|p| &p.players)
}

/// A player's pinned `GetNetworkRotation().eulerAngles`: vanilla's `viewAngles` until its first
/// tick turns it or something overrides them. Ours' `view_angles` stays zero meanwhile: it stands
/// in for vanilla's `lastReceivedTick.aimAngles`, kept across the reconnect, so a tick whose aim
/// is delta-omitted (equal to the client's zero baseline) does not turn here as it does not there.
/// Gotcha: setting `view_angles` to the pin instead moves ours' tick path (vanilla holds the raw
/// angles, e.g. yaw -134.4 for a pinned 225.6), which made 4 of 6 entries FAIL (fix-playersave 4e6b1bd80).
#[derive(Component, Debug, Clone, Copy)]
pub struct PreWindowView(pub Vec3);

/// Startup, after the save loaded: each pinned player's snapshots carry its pinned rotation and
/// its eyes face it (the last pre-window finalize's `eyes.NetworkUpdate(Euler(viewAngles))`).
/// TODO(exact): Euler of the euler-angle pin, not of vanilla's raw angles (ulps apart).
pub fn apply_view_angles(world: &mut World) {
    let Some(view) = pins(world).map(|p| p.view_angles.clone()) else { return };
    let mut set = 0;
    for (uid, [x, y, z]) in view {
        let Some(e) = super::id_pins::pinned_entity(world, uid) else { continue };
        let mut ent = world.entity_mut(e);
        let Some(mut p) = ent.get_mut::<Player>() else { continue };
        p.body_rotation = crate::math::unity::builtins::euler3(x, y, z);
        ent.insert(PreWindowView(Vec3::new(x, y, z)));
        set += 1;
    }
    tracing::debug!("pins: {set} players' view angles from before the window");
}

/// Vanilla's `viewAngles`: the pre-window pin while it holds, else ours'.
pub fn view_angles(world: &World, e: Entity) -> Option<Vec3> {
    let pinned = world.get::<PreWindowView>(e).map(|v| v.0);
    pinned.or_else(|| world.get::<Player>(e).map(|p| p.view_angles))
}

/// port: BasePlayer.OverrideViewAngles — the pre-window angles are gone with it.
#[crate::probe::hit]
pub fn override_view_angles(world: &mut World, e: Entity, v: Vec3) {
    let mut ent = world.entity_mut(e);
    ent.remove::<PreWindowView>();
    if let Some(mut p) = ent.get_mut::<Player>() {
        p.view_angles = v;
    }
}

/// The points vanilla drew for the user's next acceptance of `mission` (`PositionGenerator`'s draws aren't
/// recorded): used once.
pub fn take_accepted_points(world: &mut World, userid: u64, mission: u32) -> Option<Vec<(String, rsf_physics::Vec3)>> {
    let mut pins = world.get_resource_mut::<crate::gather::pins::SpawnPins>()?;
    let list = &mut pins.players.accepted.get_mut(&userid)?.missions;
    let i = list.iter().position(|m| m.mission_id == mission)?;
    let points = list.remove(i).instance_data?.mission_points;
    Some(points.into_iter().map(|p| (p.identifier.unwrap_or_default(), rsf_physics::v3(p.location.x, p.location.y, p.location.z))).collect())
}

/// `PlayerStateManager.GetCached(userID).missions` held from before the window, if pinned.
pub fn cached_missions(world: &World, userid: u64) -> Option<Missions> {
    pins(world)?.missions.get(&userid).cloned()
}
