//! BasePlayer's clan score on a kill (breadth pass, unwired).

use bevy_ecs::prelude::*;

use super::player::clan_id;
use super::score::add_clan_score;

/// `ClanScoreEventType` and `Clan.GetScoreForEvent`'s convars (`clan.scoreforkillingplayerinotherclan`,
/// `…killedbyplayerinotherclan`, `…killingunarmedplayer`), all 0 by default.
const CLAN_PLAYER_KILLED: (i32, i32) = (1, 0);
const CLAN_PLAYER_DIED: (i32, i32) = (2, 0);
const UNARMED_PLAYER_KILLED: (i32, i32) = (3, 0);

/// port: BasePlayer.HandleClanPlayerKilled — clan-vs-clan kill and death scores, and an unarmed
/// (sash-less) victim's.
#[crate::probe::hit]
pub fn handle_clan_player_killed(world: &mut World, player: Entity, killed_by: Option<Entity>) {
    let Some(killer) = killed_by.filter(|&k| k != player) else { return };
    let (mine, theirs) = (clan_id(world, player), clan_id(world, killer));
    if mine != 0 && theirs != 0 && mine != theirs {
        // TODO(exact): AddClanScore's `otherPlayer` (OtherSteamId / OtherClanId) isn't carried by ours.
        add_clan_score(world, player, CLAN_PLAYER_DIED);
        add_clan_score(world, killer, CLAN_PLAYER_KILLED);
    }
    let sash = crate::entity::player_flags::has_player_flag(world, player, crate::entity::player_flags::pf::DISPLAY_SASH);
    if !sash && theirs != 0 {
        add_clan_score(world, killer, UNARMED_PLAYER_KILLED);
    }
}
