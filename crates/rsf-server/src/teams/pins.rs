//! A replay's team pins (`rsf.pins`, read off vanilla's capture by tools/replay `teams`).

use std::collections::HashMap;

use serde::Deserialize;

#[derive(Deserialize, Debug, Clone, Default)]
pub struct TeamPins {
    /// Every team id vanilla's team messages carried, ascending (`create_team` continues its counter).
    #[serde(default)]
    pub team_ids: Vec<u64>,
    /// Per userid (string keys: see `gather::pins::Full`), when its `TeamUpdate` invoke ran (older
    /// captures: when vanilla sent it `CLIENT_ReceiveTeamInfo`), pins' clock seconds (`update::next_periodic`).
    #[serde(default)]
    team_updates_by_user: HashMap<String, Vec<f64>>,
    /// `team_updates_by_user` holds every run, so a due time without one is a run vanilla cancelled.
    #[serde(default)]
    pub team_runs_recorded: bool,
    /// Per team id, its first `CLIENT_ReceiveTeamInfo` in the window: `[pins' clock, teamLifetime]`.
    #[serde(default)]
    team_first_lifetimes: HashMap<String, [f64; 2]>,
}

impl TeamPins {
    pub fn first_lifetime(&self, team: u64) -> Option<[f64; 2]> {
        self.team_first_lifetimes.get(&team.to_string()).copied()
    }

    pub fn updates_of(&self, userid: u64) -> &[f64] {
        self.team_updates_by_user.get(&userid.to_string()).map_or(&[], Vec::as_slice)
    }
}
