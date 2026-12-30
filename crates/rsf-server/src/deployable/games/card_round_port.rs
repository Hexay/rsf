//! `CardGameController`'s round flow, on a [`Table`]: joining, leaving, starting and ending rounds, turn timers.
//! What each poker round does in between: `card_bets_port`; who wins: `card_payout_port`.

use rsf_proto::Message;
use rsf_proto::generated::protobuf::CardGameCardList;

use super::Timer;
use super::card_controller_port::{BLACKJACK_BUY_IN, BuyIn, CardGameState, TEXAS_BUY_IN};
use super::card_deck_port::card_index;
use super::card_host::Table;
use super::card_texas_port::poker_input::FOLD;
use crate::deployable::ctx::{self, Args};
use crate::metabolism::attribute::Kind;

const IDLE_KICK_SECONDS: i32 = 240;
const TIME_BETWEEN_TURNS: f32 = 1.0;
/// `EndRoundDelay` and `TimeBetweenRounds`: poker, blackjack.
const DELAYS: [(f32, f32); 2] = [(0.0, 8.0), (1.0, 4.0)];

/// `CardGameSounds.SoundType`
#[derive(Debug, Clone, Copy)]
pub enum Sound {
    Draw = 1,
    Shuffle = 3,
}

pub(super) fn seat_timer(seat: usize) -> Timer {
    Timer::CardTurn(seat as u8)
}

impl Table<'_> {
    pub(super) fn player_seats(&self) -> std::ops::Range<usize> {
        0..self.c.game.base.player_data().len()
    }

    pub(super) fn in_round(&self) -> Vec<usize> {
        self.player_seats().filter(|&i| self.c.game.base.player_data()[i].has_user_in_current_round()).collect()
    }

    fn buy_in(&self) -> &'static BuyIn {
        if self.is_blackjack() { &BLACKJACK_BUY_IN } else { &TEXAS_BUY_IN }
    }

    fn allowed(&self) -> i32 {
        self.c.game.base.num_players_allowed_to_play(&self.env(), self.buy_in(), None)
    }

    /// port: Facepunch.CardGames.CardGameController.JoinTable(System.UInt64)
    #[crate::probe::hit]
    pub fn join_table(&mut self, userid: u64, seat: usize) {
        if self.c.game.base.is_at_table(userid) || self.allowed() >= self.c.seats.len() as i32 {
            return;
        }
        let env = self.env();
        if let Some(p) = self.c.game.base.player_data_mut().get_mut(seat) {
            p.add_user(&env, userid);
        }
        if self.c.game.base.has_game_in_progress() || !self.try_start_new_round() {
            self.update();
        }
    }

    /// port: Facepunch.CardGames.CardGameController.LeaveTable(System.UInt64)
    /// port: Facepunch.CardGames.CardGameController.LeaveTable(Facepunch.CardGames.CardPlayerData)
    /// `ClientOnPlayerLeft` is never sent: vanilla asks `HasUserInGame` after `ClearAllData`.
    #[crate::probe::hit]
    pub fn leave_table(&mut self, userid: u64) {
        let Some(seat) = self.c.game.base.try_get_card_player_data_for(userid) else { return };
        if self.c.game.base.has_active_round() {
            self.handle_player_leaving_table(seat);
        }
        self.c.game.base.player_data_mut()[seat].clear_all_data();
        if self.c.game.base.has_active_round() && self.c.game.base.num_players_in_current_round() < self.buy_in().min_players {
            self.end_round_with_delay();
        }
        self.update();
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.HandlePlayerLeavingTable
    #[crate::probe::hit]
    fn handle_player_leaving_table(&mut self, seat: usize) {
        if self.is_blackjack() {
            return self.blackjack_player_leaving(seat);
        }
        let Some(active) = self.c.game.base.try_get_active_player() else { return };
        if seat == active {
            self.received_input(seat, FOLD, true, 0, false);
        } else if self.c.game.base.player_data()[seat].has_user_in_current_round() && seat < active && self.c.game.base.active_player_index > 0 {
            self.c.game.base.active_player_index -= 1;
        }
    }

    /// port: Facepunch.CardGames.CardGameController.TryStartNewRound
    #[crate::probe::hit]
    pub fn try_start_new_round(&mut self) -> bool {
        if self.c.game.base.has_round_in_progress_or_ending() {
            return false;
        }
        for i in self.player_seats() {
            let env = self.env();
            let playing = self.c.game.base.state() != CardGameState::NotPlaying;
            let p = &mut self.c.game.base.player_data_mut()[i];
            if !playing {
                p.last_action_time = super::card_data_port::CardTableEnv::unscaled_time(&env);
            } else if p.has_been_idle_for(&env, IDLE_KICK_SECONDS) {
                let user = p.user_id();
                self.dismount(user);
            }
        }
        if self.allowed() < self.buy_in().min_players {
            self.end_gameplay();
            return false;
        }
        for i in self.player_seats() {
            let env = self.env();
            let ok = self.c.game.base.is_allowed_to_play(&env, self.buy_in(), &self.c.game.base.player_data()[i]);
            let p = &mut self.c.game.base.player_data_mut()[i];
            if ok { p.join_round() } else { p.leave_game() }
        }
        self.c.game.base.set_state(CardGameState::InGameRound);
        if self.is_blackjack() { self.blackjack_start_round() } else { self.sub_start_round() }
        self.update();
        true
    }

    /// Off the seat, which takes the player off this table too.
    fn dismount(&mut self, userid: u64) {
        let Some(p) = self.find_player(userid) else { return };
        self.outside(|w| {
            if let Some(seat) = w.get::<crate::vehicle::mount::Mounted>(p).map(|m| m.seat) {
                crate::vehicle::dismount::dismount_player(w, p, seat, None);
            }
        });
    }

    /// port: Facepunch.CardGames.CardGameController.BeginRoundEnd
    #[crate::probe::hit]
    pub(super) fn begin_round_end(&mut self) {
        self.c.game.base.set_state(CardGameState::InGameRoundEnding);
        self.cancel_next_cycle();
        self.update();
    }

    /// port: Facepunch.CardGames.CardGameController.EndRoundWithDelay
    #[crate::probe::hit]
    pub fn end_round_with_delay(&mut self) {
        self.begin_round_end();
        self.invoke(Timer::CardEndRound, DELAYS[usize::from(self.is_blackjack())].0);
    }

    /// port: Facepunch.CardGames.CardGameController.EndRound
    #[crate::probe::hit]
    pub fn end_round(&mut self) {
        self.c.game.base.set_state(CardGameState::InGameBetweenRounds);
        self.cancel_next_cycle();
        // ClearResultsInfo keeps the winning score
        let mut results = self.c.game.base.result_info().clone();
        results.results.clear();
        self.c.game.base.set_result_info(results);
        if self.is_blackjack() { self.blackjack_end_round() } else { self.sub_end_round() }
        for i in self.in_round() {
            if let Some(p) = self.find_player(self.c.game.base.player_data()[i].user_id()).filter(|&p| crate::item_mod::can_consume(self.world, p)) {
                let now = ctx::now(self.world);
                self.world.entity_mut(p).insert(crate::item_mod::LastConsume(now));
                crate::metabolism::player_core::apply_change(self.world, p, Kind::Calories, 2.0);
                crate::metabolism::player_core::apply_change(self.world, p, Kind::Hydration, 2.0);
            }
            self.leave_current_round(i, true, false);
        }
        self.update_all_available_inputs();
        self.update();
        self.invoke(Timer::CardNewRound, DELAYS[usize::from(self.is_blackjack())].1);
    }

    /// port: Facepunch.CardGames.CardGameController.EndGameplay
    #[crate::probe::hit]
    pub(super) fn end_gameplay(&mut self) {
        if !self.c.game.base.has_game_in_progress() {
            return;
        }
        self.cancel_next_cycle();
        self.c.game.community_cards.clear();
        self.clear_dealer_cards();
        self.c.game.base.set_state(CardGameState::NotPlaying);
        self.c.game.base.player_data_mut().iter_mut().for_each(|p| p.leave_game());
        self.sync_all_local_player_cards();
        self.update();
    }

    pub(super) fn leave_current_round(&mut self, seat: usize, clear_bets: bool, early: bool) {
        let mut env = self.env();
        let p = &mut self.c.game.base.player_data_mut()[seat];
        if p.has_user_in_current_round() {
            p.leave_current_round(&mut env, clear_bets, early);
            self.cancel(seat_timer(seat));
        }
    }

    /// port: Facepunch.CardGames.CardGameController.SyncAllLocalPlayerCards
    /// port: Facepunch.CardGames.CardGameController.SyncLocalPlayerCards — each player in the game gets their own hand only.
    #[crate::probe::hit]
    pub fn sync_all_local_player_cards(&mut self) {
        for i in self.player_seats() {
            let p = &self.c.game.base.player_data()[i];
            let Some(player) = self.find_player(p.user_id()).filter(|_| p.has_user_in_game()) else { continue };
            let list = CardGameCardList { cards: p.cards.iter().map(|&c| card_index(c)).collect() };
            ctx::rpc_player(self.world, self.e, player, "ReceiveCardsForPlayer", Args(list.to_bytes().unwrap_or_default()));
        }
    }

    /// port: Facepunch.CardGames.CardGameController.StartTurnTimer
    #[crate::probe::hit]
    pub fn start_turn_timer(&mut self, seat: usize, time: f32) {
        self.invoke(seat_timer(seat), time);
        ctx::rpc_group(self.world, self.e, "ClientStartTurnTimer", Args::new().i32(seat as i32).f32(time));
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.OnTurnTimeout — the player on turn folds.
    #[crate::probe::hit]
    pub fn on_turn_timeout(&mut self, seat: usize) {
        if self.is_blackjack() {
            return self.blackjack_turn_timeout(seat);
        }
        if self.c.game.base.has_round_in_progress_or_ending() && self.c.game.base.try_get_active_player() == Some(seat) {
            self.received_input(seat, FOLD, true, 0, false);
        }
    }

    /// port: Facepunch.CardGames.CardGameController.ReceivedInputFromPlayer(Facepunch.CardGames.CardPlayerData,System.Int32,System.Boolean,System.Int32,System.Boolean)
    #[crate::probe::hit]
    pub fn received_input(&mut self, seat: usize, input: i32, count_as_action: bool, value: i32, player_initiated: bool) {
        if !self.c.game.base.has_game_in_progress() {
            return;
        }
        if player_initiated {
            let now = crate::sim::unscaled_time(self.world);
            self.c.game.base.player_data_mut()[seat].last_action_time = now;
        }
        if self.is_blackjack() {
            self.blackjack_received_input(seat, input, value, count_as_action);
        } else {
            self.sub_received_input(seat, input, value, count_as_action);
        }
        if self.c.game.base.has_active_round() {
            self.update_all_available_inputs();
            self.update();
        }
    }

    /// port: Facepunch.CardGames.CardGameController.UpdateAllAvailableInputs
    #[crate::probe::hit]
    pub fn update_all_available_inputs(&mut self) {
        for i in self.player_seats() {
            let v = if self.is_blackjack() { self.blackjack_inputs(i) } else { self.available_inputs(i) };
            self.c.game.base.player_data_mut()[i].available_inputs = v;
        }
    }

    /// port: Facepunch.CardGames.CardGameController.ServerPlaySound
    #[crate::probe::hit]
    pub fn play_sound(&mut self, sound: Sound) {
        ctx::rpc_group(self.world, self.e, "ClientPlaySound", Args::new().i32(sound as i32));
    }

    /// port: Facepunch.CardGames.CardGameController.QueueNextCycleInvoke
    #[crate::probe::hit]
    pub fn queue_next_cycle(&mut self) {
        self.invoke(Timer::CardNextCycle, TIME_BETWEEN_TURNS);
        self.c.game.base.is_waiting_between_turns = true;
        self.update();
    }

    /// port: Facepunch.CardGames.CardGameController.CancelNextCycleInvoke
    #[crate::probe::hit]
    fn cancel_next_cycle(&mut self) {
        self.cancel(Timer::CardNextCycle);
        self.c.game.base.is_waiting_between_turns = false;
    }
}
