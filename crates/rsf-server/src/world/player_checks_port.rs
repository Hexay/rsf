//! Player-facing static checks: `PlayerStateEx.IsSaveStale`, `RustRelayFakePlayer.IsFakePlayer`,
//! `TutorialIsland.ShouldPlayerBeAskedToStartTutorial`, `MonumentInfo.IsPowerPlant`. Breadth pass: unwired.

/// `ProtoBuf.PlayerState`'s save stamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerStateStamp {
    pub protocol: i32,
    pub seed: u32,
    pub save_created_time: i32,
}

/// port: PlayerStateEx.IsSaveStale — stale unless save protocol 289, this world's seed and this
/// save's `Epoch.FromDateTime(SaveRestore.SaveCreatedTime)`.
#[crate::probe::hit]
pub fn is_save_stale(state: &PlayerStateStamp, world_seed: u32, save_created_epoch: i32) -> bool {
    if state.protocol == 289 && world_seed == state.seed {
        return save_created_epoch != state.save_created_time;
    }
    true
}

/// port: RustRelayFakePlayer.IsFakePlayer — `relay` is the static `_player`.
#[crate::probe::hit]
pub fn is_fake_player<T: PartialEq>(player: Option<&T>, relay: Option<&T>) -> bool {
    player.is_some_and(|p| relay == Some(p))
}

/// What `ShouldPlayerBeAskedToStartTutorial` reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TutorialAsk {
    /// `ConVar.Server.tutorialEnabled`.
    pub tutorial_enabled: bool,
    pub is_npc: bool,
    pub is_bot: bool,
    pub is_in_tutorial: bool,
    /// `TutorialIsland.SpawnTutorialIslandForNewPlayer`.
    pub spawn_for_new_player: bool,
    /// `TutorialIsland.HasAvailableTutorialIsland`.
    pub has_available_island: bool,
    /// `GetInfoBool("client.hasdeclinedtutorial", false)`.
    pub has_declined: bool,
    /// `GetInfoBool("client.hascompletedtutorial", false)`.
    pub has_completed: bool,
}

/// port: TutorialIsland.ShouldPlayerBeAskedToStartTutorial
#[crate::probe::hit]
pub fn should_player_be_asked_to_start_tutorial(a: &TutorialAsk) -> bool {
    if !a.tutorial_enabled || a.is_npc || a.is_bot || a.is_in_tutorial || !a.spawn_for_new_player || !a.has_available_island {
        return false;
    }
    !a.has_completed && !a.has_declined
}

/// port: MonumentInfo.IsPowerPlant — `token` is `displayPhrase.token` when the phrase is valid.
// TODO(exact): string.ToLower is culture-sensitive (invariant on the server assumed)
#[crate::probe::hit]
pub fn is_power_plant(token: Option<&str>) -> bool {
    token.is_some_and(|t| t.to_lowercase().contains("power_plant"))
}
