//! What a darts board sends of its game: the three dart sync vars, the `dartsGame` record and the leaderboard
//! (`Restored.darts_game_leaderboard`, also in the save).

use std::ops::Range;

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{
    DartsGame, DartsGameDartsPlayerData, DartsGameLeaderboardDartsGameLeaderboardEntry as LeaderboardEntry, Entity as ProtoEntity,
};

use super::darts::{Darts, PlayerData};
use super::darts_port::GameType;
use crate::deployable::ctx;
use crate::entity::networkable_port::NetChildren;
use crate::entity::save::SaveInfo;
use crate::entity::saved::Restored;
use crate::entity::sync_vars::{self, NetOnly};

/// `DartSyncResetPosition`
const RESET: [f32; 3] = [-999.0; 3];
const DART: usize = 12;
const LEADERBOARD: usize = 5;

fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    (b.len() >= 3 * DART).then(|| (0..3).map(|i| i * DART..(i + 1) * DART).collect())
}

/// `dartPosition<i> = at`: queued even when equal (`RequireChange = false`).
pub(super) fn set_dart(world: &mut World, e: Entity, i: u8, at: [f32; 3]) {
    let mut b = world.get::<NetOnly>(e).map_or_else(|| vec![0; 3 * DART], |n| n.0.clone());
    let from = usize::from(i) * DART;
    b[from..from + DART].copy_from_slice(&at.map(f32::to_le_bytes).concat());
    world.entity_mut(e).insert(NetOnly(b));
    sync_vars::queue(world, e, i, layout);
}

pub(super) fn reset_darts(world: &mut World, e: Entity) {
    for i in 0..3 {
        set_dart(world, e, i, RESET);
    }
}

fn is_board(world: &World, e: Entity) -> bool {
    ctx::is(world, e, "DartsGameBoard")
}

/// The last `DartsGameMountable` added (`OnChildAdded` → `mountableRef`).
fn mountable_id(world: &World, e: Entity) -> u64 {
    let kids = world.get::<NetChildren>(e).map_or(&[][..], |c| &c.0[..]);
    kids.iter().rev().find(|&&c| ctx::is(world, c, "DartsGameMountable")).map_or(0, |&c| ctx::net_id(world, c))
}

/// port: DartsPlayerData.Save
#[crate::probe::hit]
fn save_player(p: &PlayerData) -> DartsGameDartsPlayerData {
    DartsGameDartsPlayerData {
        userid: p.user,
        darts_thrown: p.thrown,
        darts_thrown_this_turn: p.thrown_this_turn,
        time_taken: p.time_taken,
        score: p.score,
        score_this_turn: p.score_this_turn,
        state: p.state as i32,
        turn: p.turn,
        score_history: p.history.clone(),
    }
}

/// `DartsGameBoard.Save`'s `dartsGame`, never for the disk; the leaderboard is the record's own.
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if info.for_disk || !is_board(world, e) {
        return;
    }
    let mut out = DartsGame { mountable_id: NetworkableId(mountable_id(world, e)), ..Default::default() };
    if let Some(g) = world.get::<Darts>(e).and_then(|d| d.game.as_ref()) {
        out.game_type = if g.multi { GameType::Multiplayer } else { GameType::SinglePlayer } as i32;
        out.state = g.state as i32;
        out.active_player_index = i32::from(g.active != 0);
        out.players = g.players.iter().map(save_player).collect();
    }
    msg.darts_game = Some(Box::new(out));
}

/// The leaderboard's part of `SinglePlayerDartsGameController.StartPostGame`.
pub(super) fn add_result(world: &mut World, e: Entity, p: &PlayerData) {
    let name = crate::admin::find_by_id(world, p.user).map(|b| crate::admin::display_name(world, b));
    let entry = LeaderboardEntry {
        userid: p.user,
        player_name: Some(name.map_or_else(String::new, |n| crate::conn::chat::escape_rich_text(&n))),
        darts_thrown: p.thrown,
        time_taken: p.time_taken,
    };
    let Some(mut r) = world.get_mut::<Restored>(e) else { return };
    let list = &mut r.0.darts_game_leaderboard.get_or_insert_default().entries;
    list.push(entry);
    // `float.CompareTo`: NaN (a client's own time) sorts first.
    let time = |x: f32, y: f32| x.partial_cmp(&y).unwrap_or_else(|| y.is_nan().cmp(&x.is_nan()));
    list.sort_by(|x, y| x.darts_thrown.cmp(&y.darts_thrown).then_with(|| time(x.time_taken, y.time_taken)));
    list.truncate(LEADERBOARD);
}
