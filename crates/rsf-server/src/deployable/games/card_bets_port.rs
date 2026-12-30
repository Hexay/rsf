//! `TexasHoldEmController`'s betting, on a [`Table`]: blinds, a player's input, the next player, the community cards.

use super::card_data_port::CardPlayerData;
use super::card_hand_port::evaluate_poker_hand;
use super::card_host::Table;
use super::card_round_port::Sound;
use super::card_texas_port::{BIG_BLIND, SMALL_BLIND, poker_input::*};
use crate::math::cast::MonoClamp;

pub(super) const MAX_TURN_TIME: f32 = 30.0;
const ALL_IN_AMOUNT: i32 = 999_999;

impl Table<'_> {
    pub(super) fn seat(&mut self, i: usize) -> &mut CardPlayerData {
        &mut self.c.game.base.player_data_mut()[i]
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.SubStartRound
    #[crate::probe::hit]
    pub(super) fn sub_start_round(&mut self) {
        self.c.game.community_cards.clear();
        self.new_deck();
        self.c.game.set_biggest_raise_this_turn(0);
        self.c.game.clear_last_action();
        self.increment_dealer();
        self.deal_hole_cards();
        self.c.game.base.active_player_index = self.c.game.get_first_player_rel_index(true);
        self.play_sound(Sound::Shuffle);
        self.blind(BET, SMALL_BLIND);
        self.blind(RAISE, BIG_BLIND);
    }

    /// The active player bets the blind, or all they have.
    fn blind(&mut self, input: i32, value: i32) {
        let Some(i) = self.c.game.base.try_get_active_player() else { return };
        let inputs = self.available_inputs(i);
        self.seat(i).available_inputs = inputs;
        self.received_input(i, if inputs & input == input { input } else { ALL_IN }, false, value, false);
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.IncrementDealer
    #[crate::probe::hit]
    fn increment_dealer(&mut self) {
        let n = self.c.game.base.num_players_in_game();
        let g = &mut self.c.game;
        g.dealer_index = if n == 0 { 0 } else { (g.dealer_index.mono_clamp(0, n - 1) + 1) % n };
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.DealHoleCards
    #[crate::probe::hit]
    fn deal_hole_cards(&mut self) {
        for _ in 0..2 {
            for i in self.in_round() {
                if let Some(card) = self.c.deck.try_take_card() {
                    self.seat(i).cards.push(Some(card));
                }
            }
        }
        self.sync_all_local_player_cards();
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.DealCommunityCards
    #[crate::probe::hit]
    fn deal_community_cards(&mut self) -> bool {
        let n = match self.c.game.community_cards.len() {
            0 => 3,
            3 | 4 => 1,
            _ => 0,
        };
        if !self.c.game.base.has_active_round() || n == 0 {
            return false;
        }
        for _ in 0..n {
            let card = self.c.deck.try_take_card();
            self.c.game.community_cards.extend(card);
        }
        self.play_sound(Sound::Draw);
        true
    }

    /// port: Facepunch.CardGames.CardGameController.TryAddBet
    #[crate::probe::hit]
    fn try_add_bet(&mut self, i: usize, max: i32) -> i32 {
        let n = self.to_pot(i, max);
        let p = self.seat(i);
        p.bet_this_round += n;
        p.bet_this_turn += n;
        n
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.SubReceivedInputFromPlayer
    #[crate::probe::hit]
    pub(super) fn sub_received_input(&mut self, i: usize, input: i32, mut value: i32, count_as_action: bool) {
        if ![NONE, FOLD, CALL, ALL_IN, CHECK, RAISE, BET, REVEAL_HAND].contains(&input) {
            return;
        }
        let user = self.seat(i).user_id();
        if !self.c.game.base.has_active_round() {
            if input == REVEAL_HAND {
                self.seat(i).enable_sending_cards();
                let inputs = self.available_inputs(i);
                self.seat(i).available_inputs = inputs;
                self.update();
            }
            return self.set_last_action(input, user, 0);
        }
        if self.c.game.base.try_get_active_player() != Some(i) || self.seat(i).available_inputs & input != input {
            return;
        }
        let bet = self.c.game.get_current_bet();
        let mine = self.seat(i).bet_this_turn;
        let raise = self.c.game.biggest_raise_this_turn();
        let mut last = self.c.game.last_action_value();
        match input {
            FOLD => {
                self.leave_current_round(i, false, true);
                last = 0;
            }
            CALL => last = self.try_add_bet(i, bet - mine),
            RAISE | BET => {
                if mine.wrapping_add(value) < bet + raise {
                    value = bet + raise - mine;
                }
                last = self.try_add_bet(i, value);
                self.c.game.set_biggest_raise_this_turn(raise.max(last - bet));
            }
            ALL_IN => {
                last = self.try_add_bet(i, ALL_IN_AMOUNT);
                self.c.game.set_biggest_raise_this_turn(raise.max(last - bet));
            }
            CHECK => last = 0,
            _ => {}
        }
        if count_as_action && input != NONE {
            self.seat(i).set_has_completed_turn(true);
        }
        self.set_last_action(input, user, last);
        let folded = input == FOLD;
        let n = self.c.game.base.num_players_in_current_round();
        if folded && n == 1 {
            return self.end_round_with_delay();
        }
        let at = self.c.game.base.active_player_index;
        // TODO(exact): the last player folding alone divides by zero in vanilla
        let start = if !folded { (at + 1) % n.max(1) } else if at > n - 1 { 0 } else { at };
        if self.move_on(start) {
            self.update();
        }
    }

    /// The cycle's end, or the next player's turn from `start` on (`true`).
    fn move_on(&mut self, start: i32) -> bool {
        if !self.should_end_cycle()
            && let Some(next) = self.try_move_to_next_player_with_inputs(start)
        {
            self.start_turn_timer(next, MAX_TURN_TIME);
            return true;
        }
        self.end_cycle();
        false
    }

    /// port: Facepunch.CardGames.CardGameController.TryMoveToNextPlayerWithInputs
    #[crate::probe::hit]
    fn try_move_to_next_player_with_inputs(&mut self, start: i32) -> Option<usize> {
        self.c.game.base.active_player_index = start;
        let n = self.c.game.base.num_players_in_current_round();
        for tried in 0.. {
            let next = self.c.game.base.try_get_active_player();
            if let Some(i) = next.filter(|&i| self.available_inputs(i) != 0) {
                return Some(i);
            }
            if tried >= n {
                break;
            }
            self.c.game.base.active_player_index = (self.c.game.base.active_player_index + 1) % n;
        }
        None
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.StartNextCycle
    #[crate::probe::hit]
    pub fn start_next_cycle(&mut self) {
        if self.is_blackjack() {
            return self.blackjack_next_cycle();
        }
        let base = &mut self.c.game.base;
        base.is_waiting_between_turns = false;
        let n = self.c.game.base.num_players_in_game();
        let first = self.c.game.get_first_player_rel_index(false);
        let in_round = |k: &i32| self.c.game.base.to_card_player_data(*k, true).is_some_and(|i| self.c.game.base.player_data()[i].has_user_in_current_round());
        let Some(rel) = (0..n).map(|k| (first + k) % n).find(in_round) else { return self.end_round_with_delay() };
        let start = self.c.game.base.game_to_round_index(rel).mono_clamp(0, self.c.game.base.num_players_in_current_round());
        if self.move_on(start) {
            self.update_all_available_inputs();
            self.update();
        }
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.ShouldEndCycle
    #[crate::probe::hit]
    fn should_end_cycle(&self) -> bool {
        let bet = self.c.game.get_current_bet();
        self.in_round().into_iter().all(|i| {
            let p = &self.c.game.base.player_data()[i];
            self.scrap(i) <= 0 || (p.bet_this_turn == bet && p.has_completed_turn())
        })
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.EndCycle
    #[crate::probe::hit]
    fn end_cycle(&mut self) {
        self.c.game.base.player_data_mut().iter_mut().for_each(|p| p.set_has_completed_turn(false));
        self.c.game.set_biggest_raise_this_turn(0);
        if self.deal_community_cards() {
            return self.queue_next_cycle();
        }
        for i in self.in_round() {
            let hand: Vec<_> = self.c.game.base.player_data()[i].cards.iter().copied().flatten().chain(self.c.game.community_cards.iter().copied()).collect();
            self.seat(i).final_score = i32::from(evaluate_poker_hand(&hand));
        }
        self.end_round_with_delay();
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.GetAvailableInputsForPlayer
    #[crate::probe::hit]
    pub(super) fn available_inputs(&self, i: usize) -> i32 {
        let base = &self.c.game.base;
        let p = &base.player_data()[i];
        if base.is_waiting_between_turns {
            return NONE;
        }
        if !base.has_active_round() {
            let can_reveal = !p.left_round_early() && !p.cards.is_empty() && !p.send_card_details();
            return if can_reveal { REVEAL_HAND } else { NONE };
        }
        let scrap = self.scrap(i);
        if base.try_get_active_player() != Some(i) || scrap <= 0 {
            return NONE;
        }
        let (bet, mine) = (self.c.game.get_current_bet(), p.bet_this_turn);
        let open = self.pot() == 0 || self.anyone_else_can_bet_more(i);
        let mut v = FOLD;
        if open || mine + scrap <= bet {
            v |= ALL_IN;
        }
        if mine >= bet {
            v |= CHECK;
        } else if scrap >= bet - mine {
            v |= CALL;
        }
        if scrap >= self.c.game.get_current_min_raise(p) && open {
            v |= if self.c.game.biggest_raise_this_turn() != 0 { RAISE } else { BET };
        }
        v
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.AnyoneElseCanBetMore — whoever has scrap at the table, folded or not.
    #[crate::probe::hit]
    fn anyone_else_can_bet_more(&self, excluding: usize) -> bool {
        self.player_seats().any(|i| i != excluding && self.scrap(i) > 0)
    }
}
