//! A replay's notification pins (`rsf.pins`, read off vanilla's capture by tools/replay `missions`).

use std::collections::HashMap;

use serde::Deserialize;

#[derive(Deserialize, Debug, Clone, Default)]
pub struct NotifyPins {
    /// Per userid (string keys: see `gather::pins::Full`), when vanilla sent it
    /// `Client_ReceiveValidMissionStates`, pins' clock seconds (`missions::frame`).
    #[serde(default)]
    mission_sends_by_user: HashMap<String, Vec<f64>>,
    /// The subset that answered a request (FinishLoading or the RPC) at once, the queue done.
    #[serde(default)]
    mission_at_once_by_user: HashMap<String, Vec<f64>>,
    /// The `SendRelationships` runs that sent something, pins' clock seconds (`contacts::frame`).
    #[serde(default)]
    pub contacts_sends: Vec<f64>,
    /// Per entity net id, when vanilla sent its `PackedSyncVar`, on its `Time.time` (`deep_sea`).
    #[serde(default)]
    sync_sends: HashMap<String, Vec<f64>>,
    /// Users whose modifiers vanilla had not sent when the window opened (tools/replay
    /// `modifier_sends`).
    #[serde(default)]
    modifiers_unsent_users: Vec<u64>,
    /// Per userid, when each vanilla update that ran EnterGame began, pins' clock seconds
    /// (`entity::admission`).
    #[serde(default)]
    enter_games_by_user: HashMap<String, Vec<f64>>,
    /// Per userid connected in the window, vanilla's `UpdateRichPresenceState` sends as
    /// `[t, category]` on the pins' clock (tools/replay `presence_sends`; `entity::life_story`).
    #[serde(default)]
    presence_sends_by_user: HashMap<String, Vec<[f64; 2]>>,
}

fn of(map: &HashMap<String, Vec<f64>>, userid: u64) -> &[f64] {
    map.get(&userid.to_string()).map_or(&[], Vec::as_slice)
}

impl NotifyPins {
    pub fn mission_sends_of(&self, userid: u64) -> &[f64] {
        of(&self.mission_sends_by_user, userid)
    }

    pub fn mission_at_once_of(&self, userid: u64) -> &[f64] {
        of(&self.mission_at_once_by_user, userid)
    }

    pub fn modifiers_unsent(&self, userid: u64) -> bool {
        self.modifiers_unsent_users.contains(&userid)
    }

    pub fn enter_games_of(&self, userid: u64) -> &[f64] {
        of(&self.enter_games_by_user, userid)
    }

    pub fn sync_sends_of(&self, entity: u64) -> &[f64] {
        of(&self.sync_sends, entity)
    }

    /// `None` when the user was not connected in the capture (unpinned).
    pub fn presence_sends_of(&self, userid: u64) -> Option<&[[f64; 2]]> {
        self.presence_sends_by_user.get(&userid.to_string()).map(Vec::as_slice)
    }
}
