//! `BlackjackController`'s players, on a [`Table`]: what each may do, their input, bets, the turn's timeout, leaving.

use bevy_ecs::prelude::World;

use super::card_bets_port::MAX_TURN_TIME;
use super::card_blackjack_port::{ACE, CardsValueMode, Hand, blackjack_input::*, get_card_value, has_21, has_any_aces, has_busted};
use super::card_controller_port::BLACKJACK_BUY_IN;
use super::card_host::Table;
use super::card_round_port::seat_timer;
use crate::math::mathf::floor_to_int;

/// `BlackjackController.BetType`
enum BetType {
    Main,
    Split,
    Insurance,
}

/// port: BlackjackMachine.get_maxbet
#[crate::probe::hit]
pub fn maxbet(world: &World) -> i32 {
    crate::conn::convars::int(world, "blackjackmachine.maxbet", 500)
}

impl Table<'_> {
    pub fn is_blackjack(&self) -> bool {
        self.c.blackjack.is_some()
    }

    pub(super) fn dealer_cards(&self) -> &[Option<super::card_deck_port::PlayingCard>] {
        self.c.blackjack.as_ref().map_or(&[], |b| &b.dealer_cards)
    }

    fn draw_to(&mut self, i: usize) {
        let card = self.c.deck.try_take_card();
        self.seat(i).cards.push(card);
    }

    fn hand(&self, i: usize) -> &Hand {
        &self.c.game.base.player_data()[i].cards
    }

    /// port: Facepunch.CardGames.BlackjackController.get_AllBetsPlaced
    #[crate::probe::hit]
    pub fn all_bets_placed(&self) -> bool {
        self.c.game.base.has_round_in_progress_or_ending() && self.in_round().into_iter().all(|i| self.c.game.base.player_data()[i].bet_this_round != 0)
    }

    /// port: Facepunch.CardGames.BlackjackController.CanSplit
    /// port: Facepunch.CardGames.BlackjackController.HasSplit
    #[crate::probe::hit]
    fn can_split(&self, i: usize) -> bool {
        let p = &self.c.game.base.player_data()[i];
        let [Some(a), Some(b)] = p.cards[..] else { return false };
        !p.has_split() && self.scrap(i) >= p.bet_this_round && get_card_value(a, CardsValueMode::Low) == get_card_value(b, CardsValueMode::Low)
    }

    /// port: Facepunch.CardGames.BlackjackController.CanDoubleDown
    #[crate::probe::hit]
    fn can_double_down(&self, i: usize) -> bool {
        let p = &self.c.game.base.player_data()[i];
        p.cards.len() == 2 && !has_any_aces(&p.cards) && self.scrap(i) >= p.bet_this_round
    }

    /// port: Facepunch.CardGames.BlackjackController.CanTakeInsurance — on the dealer's open ace.
    #[crate::probe::hit]
    fn can_take_insurance(&self, i: usize) -> bool {
        let p = &self.c.game.base.player_data()[i];
        let [_, Some(open)] = self.dealer_cards() else { return false };
        open.rank == ACE && p.blackjack.as_ref().is_some_and(|b| b.insurance_bet_this_round <= 0) && self.scrap(i) >= half(p.bet_this_round)
    }

    /// port: Facepunch.CardGames.BlackjackController.GetAvailableInputsForPlayer
    #[crate::probe::hit]
    pub(super) fn blackjack_inputs(&self, i: usize) -> i32 {
        let base = &self.c.game.base;
        let p = &base.player_data()[i];
        if base.is_waiting_between_turns || p.has_completed_turn() || !p.has_user_in_current_round() || !base.has_active_round() {
            return NONE;
        }
        if !self.all_bets_placed() {
            return SUBMIT_BET | MAX_BET;
        }
        let more = [(!has_21(&p.cards), HIT), (self.can_split(i), SPLIT), (self.can_double_down(i), DOUBLE_DOWN), (self.can_take_insurance(i), INSURANCE)];
        more.into_iter().filter(|m| m.0).fold(STAND, |v, m| v | m.1)
    }

    /// port: Facepunch.CardGames.BlackjackController.SubReceivedInputFromPlayer
    #[crate::probe::hit]
    pub(super) fn blackjack_received_input(&mut self, i: usize, input: i32, value: i32, count_as_action: bool) {
        if !ALL.contains(&input) {
            return;
        }
        let user = self.seat(i).user_id();
        if !self.c.game.base.has_active_round() {
            return self.set_last_action(input, user, 0);
        }
        // both phases open with this test
        if input != ABANDON && (input == NONE || self.seat(i).available_inputs & input != input) {
            return;
        }
        let done = if self.all_bets_placed() { self.do_in_round_player_input(i, input) } else { self.do_betting_phase_player_input(i, input, value, count_as_action) };
        let Some(value) = done else { return };
        self.cancel(seat_timer(i));
        self.set_last_action(input, user, value);
        if self.c.game.base.num_players_in_current_round() == 0 {
            return self.end_gameplay();
        }
        if self.blackjack_should_end_cycle() {
            return self.blackjack_end_cycle();
        }
        let p = self.seat(i);
        if p.has_user_in_current_round() && !p.has_completed_turn() {
            self.start_turn_timer(i, MAX_TURN_TIME);
        }
        self.update();
    }

    /// port: Facepunch.CardGames.BlackjackController.DoInRoundPlayerInput — the last action's value; `None`: refused.
    #[crate::probe::hit]
    fn do_in_round_player_input(&mut self, i: usize, input: i32) -> Option<i32> {
        let mut value = 0;
        match input {
            HIT => self.draw_to(i),
            STAND => self.finish_hand(i),
            SPLIT => {
                let second = self.seat(i).cards.remove(1);
                self.draw_to(i);
                let drawn = self.c.deck.try_take_card();
                if let Some(b) = &mut self.seat(i).blackjack {
                    b.split_cards.extend([second, drawn]);
                }
                value = self.try_make_bet(i, self.bet(i), BetType::Split);
                if second.is_some_and(|c| c.rank == ACE) {
                    self.seat(i).set_has_completed_turn(true);
                }
            }
            DOUBLE_DOWN => {
                value = self.try_make_bet(i, self.bet(i), BetType::Main);
                self.draw_to(i);
                self.finish_hand(i);
            }
            INSURANCE => value = self.try_make_bet(i, half(self.bet(i)), BetType::Insurance),
            ABANDON => self.seat(i).leave_game(),
            _ => return None,
        }
        if has_busted(self.hand(i)) {
            self.finish_hand(i);
        }
        if has_21(self.hand(i)) && !self.can_take_insurance(i) && !self.can_double_down(i) && !self.can_split(i) {
            self.finish_hand(i);
        }
        Some(value)
    }

    /// On to the split hand, or the turn is over.
    fn finish_hand(&mut self, i: usize) {
        if !self.seat(i).try_switch_to_split_hand() {
            self.seat(i).set_has_completed_turn(true);
        }
    }

    /// port: Facepunch.CardGames.BlackjackController.DoBettingPhasePlayerInput
    #[crate::probe::hit]
    fn do_betting_phase_player_input(&mut self, i: usize, input: i32, value: i32, count_as_action: bool) -> Option<i32> {
        let max = maxbet(self.world);
        let amount = match input {
            SUBMIT_BET if value < BLACKJACK_BUY_IN.min_buy_in || value > max => return None,
            SUBMIT_BET => value,
            MAX_BET => max,
            ABANDON => {
                self.seat(i).leave_game();
                return Some(0);
            }
            _ => return Some(0),
        };
        let bet = Some(self.try_make_bet(i, amount, BetType::Main)).filter(|&n| n > 0)?;
        if count_as_action {
            self.seat(i).set_has_completed_turn(true);
        }
        Some(bet)
    }

    /// port: Facepunch.CardGames.BlackjackController.TryMakeBet
    #[crate::probe::hit]
    fn try_make_bet(&mut self, i: usize, max: i32, kind: BetType) -> i32 {
        let n = self.to_pot(i, max);
        let p = self.seat(i);
        match (kind, &mut p.blackjack) {
            (BetType::Main, _) => {
                p.bet_this_turn += n;
                p.bet_this_round += n;
            }
            (BetType::Split, Some(b)) => b.split_bet_this_round += n,
            (BetType::Insurance, Some(b)) => b.insurance_bet_this_round += n,
            _ => {}
        }
        n
    }

    /// port: Facepunch.CardGames.BlackjackController.HandlePlayerLeavingTable
    #[crate::probe::hit]
    pub(super) fn blackjack_player_leaving(&mut self, i: usize) {
        if self.seat(i).has_user_in_current_round() {
            self.received_input(i, ABANDON, true, 0, false);
        }
    }

    /// port: Facepunch.CardGames.BlackjackController.OnTurnTimeout — stands, or bets the minimum, or is out. `ClientOnPlayerLeft`
    /// is never sent: vanilla asks `HasUserInGame` after `ClearAllData`.
    #[crate::probe::hit]
    pub(super) fn blackjack_turn_timeout(&mut self, i: usize) {
        let p = self.seat(i);
        if !p.has_user_in_current_round() || p.has_completed_turn() {
            return;
        }
        let inputs = p.available_inputs;
        if self.all_bets_placed() {
            if inputs & STAND == STAND {
                // twice, as vanilla: the second stands the split hand too
                self.received_input(i, STAND, true, 0, false);
                return self.received_input(i, STAND, true, 0, false);
            }
        } else if inputs & SUBMIT_BET == SUBMIT_BET && self.scrap(i) >= BLACKJACK_BUY_IN.min_buy_in {
            return self.received_input(i, SUBMIT_BET, true, BLACKJACK_BUY_IN.min_buy_in, false);
        }
        self.received_input(i, ABANDON, true, 0, false);
        self.seat(i).clear_all_data();
        if self.c.game.base.has_active_round() && self.c.game.base.num_players_in_current_round() < BLACKJACK_BUY_IN.min_players {
            self.begin_round_end();
        }
        self.update();
    }
}

fn half(bet: i32) -> i32 {
    floor_to_int(bet as f32 / 2.0)
}
