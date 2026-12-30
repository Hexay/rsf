//! `BlackjackController`'s round, on a [`Table`]: the shuffle, dealing, the dealer's own play, results and payouts.

use rsf_proto::Message;

use super::Timer;
use super::card_bets_port::MAX_TURN_TIME;
use super::card_blackjack_port::{CardsValueMode, Hand, NUM_DECKS, get_cards_value, get_optimal_cards_value, has_blackjack, has_busted, results_to_int};
use super::card_chips::{scrap_id, shuffled};
use super::card_host::Table;
use super::card_round_port::{Sound, seat_timer};
use crate::deployable::ctx::{self, Args};
use crate::loot::LootInventory;
use crate::loot::add_item::{LimitStack, add_item};
use crate::math::mathf::floor_to_int;

const DEALER_MOVE_TIME: f32 = 1.0;

/// `BlackjackController.BlackjackRoundResult`
mod result {
    pub const NONE: i32 = 0;
    pub const BUST: i32 = 1;
    pub const LOSS: i32 = 2;
    pub const STANDOFF: i32 = 3;
    pub const WIN: i32 = 4;
    pub const BLACKJACK_WIN: i32 = 5;
}

/// The dealer's hand at the end of a round.
struct Dealer {
    /// 0: bust
    value: i32,
    blackjack: bool,
}

impl Table<'_> {
    fn dealer_draws(&mut self) {
        let card = self.c.deck.try_take_card();
        if let Some(b) = &mut self.c.blackjack {
            b.dealer_cards.push(card);
        }
    }

    /// port: Facepunch.CardGames.BlackjackController.SubEndGameplay
    #[crate::probe::hit]
    pub(super) fn clear_dealer_cards(&mut self) {
        if let Some(b) = &mut self.c.blackjack {
            b.dealer_cards.clear();
        }
    }

    /// port: Facepunch.CardGames.BlackjackController.SubStartRound
    #[crate::probe::hit]
    pub(super) fn blackjack_start_round(&mut self) {
        self.clear_dealer_cards();
        self.c.deck = shuffled(self.world, NUM_DECKS);
        self.c.game.clear_last_action();
        self.play_sound(Sound::Shuffle);
        for i in self.in_round() {
            self.seat(i).enable_sending_cards();
            self.seat(i).available_inputs = self.blackjack_inputs(i);
            self.start_turn_timer(i, MAX_TURN_TIME);
        }
    }

    /// port: Facepunch.CardGames.BlackjackController.StartNextCycle
    #[crate::probe::hit]
    pub(super) fn blackjack_next_cycle(&mut self) {
        self.c.game.base.is_waiting_between_turns = false;
        if self.blackjack_should_end_cycle() {
            return self.blackjack_end_cycle();
        }
        for i in self.in_round() {
            self.start_turn_timer(i, MAX_TURN_TIME);
        }
        self.update_all_available_inputs();
        self.update();
    }

    /// port: Facepunch.CardGames.BlackjackController.ShouldEndCycle
    #[crate::probe::hit]
    pub(super) fn blackjack_should_end_cycle(&self) -> bool {
        self.in_round().into_iter().all(|i| self.c.game.base.player_data()[i].has_completed_turn())
    }

    /// port: Facepunch.CardGames.BlackjackController.EndCycle — deals after the bets; after the players' turns the dealer
    /// plays, unless every hand is bust or every hand is a blackjack.
    #[crate::probe::hit]
    pub(super) fn blackjack_end_cycle(&mut self) {
        for i in self.player_seats() {
            self.cancel(seat_timer(i));
            self.seat(i).set_has_completed_turn(false);
        }
        if self.dealer_cards().is_empty() {
            self.deal_initial_cards();
            self.play_sound(Sound::Draw);
            return self.queue_next_cycle();
        }
        let seats = self.c.game.base.player_data().iter().filter(|p| p.has_user_in_current_round());
        let hands: Vec<&Hand> = seats.flat_map(|p| std::iter::once(&p.cards).chain(p.blackjack.iter().map(|b| &b.split_cards).filter(|c| !c.is_empty()))).collect();
        let decided = hands.iter().all(|h| has_busted(h)) || hands.iter().all(|h| has_blackjack(h));
        self.play_sound(Sound::Draw);
        if decided {
            return self.end_round_with_delay();
        }
        self.invoke(Timer::CardDealerPlay, DEALER_MOVE_TIME);
        self.begin_round_end();
    }

    /// port: Facepunch.CardGames.BlackjackController.DealerPlayInvoke
    #[crate::probe::hit]
    pub(super) fn dealer_play(&mut self) {
        let high = get_cards_value(self.dealer_cards(), CardsValueMode::High);
        if get_cards_value(self.dealer_cards(), CardsValueMode::Low) < 17 && !(18..=21).contains(&high) {
            self.dealer_draws();
            self.play_sound(Sound::Draw);
            self.invoke(Timer::CardDealerPlay, DEALER_MOVE_TIME);
            self.update();
        } else {
            self.end_round_with_delay();
        }
    }

    /// port: Facepunch.CardGames.BlackjackController.DealInitialCards — a dealt blackjack ends that player's turn.
    #[crate::probe::hit]
    fn deal_initial_cards(&mut self) {
        if !self.c.game.base.has_active_round() {
            return;
        }
        for second in [false, true] {
            for i in self.in_round() {
                let card = self.c.deck.try_take_card();
                let p = self.seat(i);
                p.cards.push(card);
                if second && has_blackjack(&p.cards) {
                    p.set_has_completed_turn(true);
                }
            }
            self.dealer_draws();
        }
    }

    /// port: Facepunch.CardGames.BlackjackController.SubEndRound — with nobody left in the round the pot stays as it is.
    #[crate::probe::hit]
    pub(super) fn blackjack_end_round(&mut self) {
        let value = Some(get_optimal_cards_value(self.dealer_cards())).filter(|&v| v <= 21).unwrap_or(0);
        let dealer = Dealer { value, blackjack: has_blackjack(self.dealer_cards()) };
        self.set_winning_score(value);
        if self.c.game.base.num_players_in_current_round() == 0 {
            return self.declare_results();
        }
        for i in self.in_round() {
            let p = self.seat(i).clone();
            let (main, mut won) = self.check_result(&dealer, &p.cards, p.bet_this_round);
            let b = p.blackjack.clone().unwrap_or_default();
            let (split, split_won) = self.check_result(&dealer, &b.split_cards, b.split_bet_this_round);
            won += split_won;
            let insured = if dealer.blackjack && b.insurance_bet_this_round > 0 { floor_to_int(b.insurance_bet_this_round as f32 * 3.0) } else { 0 };
            won += insured;
            self.add_round_result(i, won - p.get_total_bet_this_round(), results_to_int(main, split, insured));
            self.blackjack_pay_out(i, won);
        }
        self.clear_pot();
        self.declare_results();
    }

    fn declare_results(&mut self) {
        let args = Args(self.c.game.base.result_info().to_bytes().unwrap_or_default());
        ctx::rpc_group(self.world, self.e, "OnResultsDeclared", args);
    }

    fn set_winning_score(&mut self, score: i32) {
        let mut r = self.c.game.base.result_info().clone();
        r.winning_score = score;
        self.c.game.base.set_result_info(r);
    }

    /// `SubEndRound`'s local `CheckResult`: the hand's result and its winnings, the bet included.
    fn check_result(&mut self, dealer: &Dealer, cards: &Hand, bet: i32) -> (i32, i32) {
        if cards.is_empty() {
            return (result::NONE, 0);
        }
        let value = get_optimal_cards_value(cards);
        if value > 21 {
            return (result::BUST, 0);
        }
        if value > self.c.game.base.result_info().winning_score {
            self.set_winning_score(value);
        }
        let blackjack = has_blackjack(cards);
        match (dealer.blackjack, blackjack) {
            (true, true) => (result::STANDOFF, bet),
            (true, false) => (result::LOSS, 0),
            (false, true) if value >= dealer.value => (result::BLACKJACK_WIN, floor_to_int(bet as f32 * 2.5)),
            (false, false) if value > dealer.value => (result::WIN, floor_to_int(bet as f32 * 2.0)),
            (false, false) if value == dealer.value => (result::STANDOFF, bet),
            _ => (result::LOSS, 0),
        }
    }

    /// port: Facepunch.CardGames.BlackjackController.PayOut — new chips, not the pot's.
    #[crate::probe::hit]
    fn blackjack_pay_out(&mut self, i: usize, winnings: i32) {
        let Some(s) = self.storage(i).filter(|_| winnings != 0) else { return };
        let Some(mut c) = self.world.get::<LootInventory>(s).map(|l| l.0.clone()) else { return };
        let scrap = scrap_id(self.world);
        add_item(self.world, Some(s), &mut c, scrap, winnings, LimitStack::None);
        if let Some(mut l) = self.world.get_mut::<LootInventory>(s) {
            l.0 = c;
        }
    }
}
