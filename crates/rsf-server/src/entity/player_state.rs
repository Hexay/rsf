//! BasePlayer's name, injure state, hostile pause, spectators, demo and achievement stubs
//! (breadth pass, unwired).

use bevy_ecs::prelude::*;

use super::player::Player;
use super::player_net::InjureState;

/// `_lastSetName` (the raw name last given to `displayName`).
#[derive(Component, Debug, Clone, Default)]
pub struct LastSetName(pub String);

/// port: BasePlayer.set_displayName — a changed name is sanitized against the userid.
#[crate::probe::hit]
pub fn set_display_name(world: &mut World, player: Entity, value: &str) {
    if world.get::<LastSetName>(player).is_some_and(|n| n.0 == value) {
        return;
    }
    let Some(userid) = world.get::<Player>(player).map(|p| p.userid) else { return };
    let name = super::player_misc::sanitize_player_name_string(value, userid);
    world.entity_mut(player).insert(LastSetName(value.to_owned()));
    if let Some(mut p) = world.get_mut::<Player>(player) {
        p.name = name;
    }
}

/// port: BasePlayer.get_displayName — `NameHelper.Get(userID, _displayName)`.
#[crate::probe::hit]
pub fn display_name(world: &World, player: Entity) -> Option<String> {
    // TODO(exact): needs NameHelper.Get (server side: the stored name unless an override is set).
    world.get::<Player>(player).map(|p| p.name.clone())
}

/// `playerInjureState`.
#[derive(Component, Debug, Clone, Copy)]
pub struct PlayerInjureState(pub InjureState);

/// port: BasePlayer.set_PlayerInjureState
#[crate::probe::hit]
pub fn set_player_injure_state(world: &mut World, player: Entity, value: InjureState) {
    if world.get::<PlayerInjureState>(player).map(|s| s.0) != Some(value) {
        // Analytics.Azure.OnPlayerChangeInjureState is telemetry: skipped.
        world.entity_mut(player).insert(PlayerInjureState(value));
    }
}

/// `hostilePauseTime` (realtime seconds; 0 = none).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct HostilePauseTime(pub f32);

/// port: BasePlayer.IsHostilePaused
#[crate::probe::hit]
pub fn is_hostile_paused(world: &World, player: Entity) -> bool {
    // TODO(exact): realtimeSinceStartup; sim seconds stand in.
    let now = world.resource::<crate::sim::SimTime>().seconds();
    now < world.get::<HostilePauseTime>(player).map_or(0.0, |t| t.0)
}

/// port: BasePlayer.DropSpectators — every spectator stops watching (a spectator stops spectating).
#[crate::probe::hit]
pub fn drop_spectators(world: &mut World, player: Entity) {
    if !super::player_net::is_being_spectated(world, player) {
        if super::player_flags::is_spectating(world, player) {
            // TODO(exact): needs BasePlayer.StopSpectating.
        }
        return;
    }
    for _s in super::player_net::get_spectators(world, player).into_iter().rev() {
        // TODO(exact): needs BasePlayer.SpectatePlayer(null).
    }
}

/// port: BasePlayer.StopServerDemoRecording — ours never records server demos (`IsRecording` false).
#[crate::probe::hit]
pub fn stop_server_demo_recording(_world: &mut World, _player: Entity) {}

/// port: BasePlayer.GiveAchievement — `GameInfo.HasAchievements` is `IsOfficialServer`, never ours.
#[crate::probe::hit]
pub fn give_achievement(_world: &mut World, _player: Entity, _name: &str) -> bool {
    false
}

/// `clanSizeAchievementCheckDisabled`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct ClanSizeAchievementCheckDisabled;

/// port: BasePlayer.CheckClanProgressiveAchievements — a connected human in a clan of 10+ earns CLAN_SIZE once.
#[crate::probe::hit]
pub fn check_clan_progressive_achievements(world: &mut World, player: Entity, clan_members: Option<usize>) {
    let Some(members) = clan_members else { return };
    let connected = world.get::<Player>(player).is_some_and(|p| p.owner.is_some());
    if world.get::<ClanSizeAchievementCheckDisabled>(player).is_none()
        && !super::player_flags::is_bot(world, player)
        && connected
        && !super::player_flags::is_in_tutorial(world, player)
        && members >= 10
        && give_achievement(world, player, "CLAN_SIZE")
    {
        world.entity_mut(player).insert(ClanSizeAchievementCheckDisabled);
    }
}
