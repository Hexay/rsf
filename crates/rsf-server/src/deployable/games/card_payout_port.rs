//! `TexasHoldEmController.SubEndRound` (the winners' shares) and what a destroyed table pays back, on a [`Table`].

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::CardGameRoundResultsResult;

use super::card_host::{Table, with};
use crate::deployable::ctx::{self, Args};
use crate::entity::inventory::PlayerInventory;
use crate::item::moves::MAIN;
use crate::loot::{LootInventory, component_take};

/// `TexasHoldEmController.PokerRoundResult`
const PRIMARY_WINNER: i32 = 1;
const SECONDARY_WINNER: i32 = 2;

impl Table<'_> {
    pub(super) fn bet(&self, i: usize) -> i32 {
        self.c.game.base.player_data()[i].bet_this_round
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.SubEndRound — one pot per level of bets, the lowest first, each to
    /// the best hands still in the round.
    #[crate::probe::hit]
    pub(super) fn sub_end_round(&mut self) {
        let mut betting: Vec<usize> = self.player_seats().filter(|&i| self.bet(i) > 0).collect();
        if betting.is_empty() {
            return self.clear_pot();
        }
        let showdown = self.in_round().len() > 1;
        // chips of players who left the table
        let in_game: i32 = self.c.game.base.player_data().iter().filter(|p| p.has_user_in_game()).map(|p| p.bet_this_round).sum();
        let mut extra = self.pot() - in_game;
        for p in self.c.game.base.player_data_mut() {
            p.remaining_to_pay_out = p.bet_this_round;
        }
        let mut code = PRIMARY_WINNER;
        while betting.len() > 1 {
            let level = betting.iter().map(|&i| self.bet(i)).min().unwrap_or(0);
            let pot = level * betting.len() as i32;
            for &i in &betting {
                self.c.game.base.player_data_mut()[i].bet_this_round -= level;
            }
            let score = |t: &Self, i: usize| t.c.game.base.player_data()[i].final_score;
            let best = self.in_round().into_iter().map(|i| score(self, i)).min().unwrap_or(i32::MAX);
            if code == PRIMARY_WINNER {
                let mut r = self.c.game.base.result_info().clone();
                r.winning_score = best;
                self.c.game.base.set_result_info(r);
            }
            let winners: Vec<usize> = self.in_round().into_iter().filter(|&i| score(self, i) == best).collect();
            let share = crate::math::cast::f32_i32(((pot + extra) as f32 / winners.len() as f32).ceil());
            extra = 0;
            for i in winners {
                if showdown {
                    self.c.game.base.player_data_mut()[i].enable_sending_cards();
                }
                self.pay_out(i, share);
                self.add_round_result(i, share, code);
            }
            betting.retain(|&i| self.bet(i) != 0);
            code = SECONDARY_WINNER;
        }
        if let [last] = betting[..] {
            let rest = self.bet(last) + extra;
            self.pay_out(last, rest);
            let code = if self.c.game.base.result_info().results.is_empty() { PRIMARY_WINNER } else { SECONDARY_WINNER };
            self.add_round_result(last, rest, code);
        }
        let args = Args(self.c.game.base.result_info().to_bytes().unwrap_or_default());
        ctx::rpc_group(self.world, self.e, "OnResultsDeclared", args);
        if self.pot() > 0 {
            self.clear_pot();
        }
    }

    /// port: Facepunch.CardGames.CardGameController.AddRoundResult
    /// TODO(exact): TexasHoldEmController's `won_hand_texas_holdem` Steam stat.
    #[crate::probe::hit]
    pub(super) fn add_round_result(&mut self, i: usize, winnings: i32, result_code: i32) {
        let id = self.c.game.base.player_data()[i].user_id();
        let mut r = self.c.game.base.result_info().clone();
        match r.results.iter_mut().find(|x| x.id == id) {
            Some(x) => x.winnings += winnings,
            None => r.results.push(CardGameRoundResultsResult { id, winnings, result_code }),
        }
        self.c.game.base.set_result_info(r);
    }

    /// port: Facepunch.CardGames.CardGameController.OnTableDestroyed — bets back, the rest of the pot shared.
    #[crate::probe::hit]
    fn on_table_destroyed(&mut self) {
        if self.c.game.base.has_game_in_progress() {
            let in_game: Vec<usize> = self.player_seats().filter(|&i| self.c.game.base.player_data()[i].has_user_in_game()).collect();
            for &i in &in_game {
                self.pay_out(i, self.c.game.base.player_data()[i].get_total_bet_this_round());
            }
            // TODO(exact): chips but nobody in the game divides by zero in vanilla
            let share = i32::try_from(in_game.len()).ok().filter(|&n| n > 0).map_or(0, |n| self.pot() / n);
            for &i in &in_game {
                self.pay_out(i, share);
            }
        }
        for i in self.player_seats() {
            if self.c.game.base.player_data()[i].has_user()
                && let Some(p) = self.find_player(self.c.game.base.player_data()[i].user_id())
                && let Some(s) = self.storage(i)
            {
                to_player(self.world, s, p);
            }
        }
    }
}

/// The stack in `storage`'s slot 0 to `player`'s main inventory; `false` when there is none.
pub fn to_player(world: &mut World, storage: Entity, player: Entity) -> bool {
    let Some(LootInventory(c)) = world.get(storage) else { return false };
    let Some(item) = c.slot(0).map(|i| c.items[i].clone()) else { return false };
    let Some(main) = world.get::<PlayerInventory>(player).map(|inv| inv.containers.0[MAIN].uid) else { return false };
    let (uid, all) = (item.uid, item.amount);
    component_take::move_out(world, player, storage, item, main, -1, all, |world, left| {
        if let Some(mut inv) = world.get_mut::<LootInventory>(storage) {
            component_take::settle_in(&mut inv.0, uid, left);
        }
    });
    true
}

/// port: BaseCardGameEntity.DoServerDestroy — the players' chips back, then whatever is left dropped.
#[crate::probe::hit]
pub fn do_server_destroy(world: &mut World, e: Entity) {
    let Some(left) = with(world, e, |t| {
        t.on_table_destroyed();
        t.storages_then_pot()
    }) else {
        return;
    };
    for s in left {
        crate::loot::drop_items(world, s);
    }
}
