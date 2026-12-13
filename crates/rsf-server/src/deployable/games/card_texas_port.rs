//! `Facepunch.CardGames.TexasHoldEmController`'s state, seat lookups and save. Betting rounds and
//! hand evaluation (`PokerLib`) are not ported. Breadth pass: unwired.

use rsf_proto::generated::protobuf::{CardGame, CardGameTexasHoldEm};

use super::card_controller_port::{CardControllerEnv, CardGameController};
use super::card_data_port::CardPlayerData;
use super::card_deck_port::{PlayingCard, card_index};

/// `TexasHoldEmController.PokerInputOption` flags.
pub mod poker_input {
    pub const NONE: i32 = 0;
    pub const FOLD: i32 = 1;
    pub const CALL: i32 = 2;
    pub const ALL_IN: i32 = 4;
    pub const CHECK: i32 = 8;
    pub const RAISE: i32 = 0x10;
    pub const BET: i32 = 0x20;
    pub const REVEAL_HAND: i32 = 0x40;
}

pub const SMALL_BLIND: i32 = 5;
pub const BIG_BLIND: i32 = 10;

/// `TexasHoldEmController` over its base controller.
#[derive(Debug, Clone, Default)]
pub struct TexasHoldEm {
    pub base: CardGameController,
    pub community_cards: Vec<PlayingCard>,
    pub dealer_index: i32,
    last_action: i32,
    last_action_target: u64,
    last_action_value: i32,
    biggest_raise_this_turn: i32,
}

/// port: Facepunch.CardGames.TexasHoldEmController.GetNewCardPlayerData — a server seat with the table's scrap id.
#[crate::probe::hit]
pub fn get_new_card_player_data(scrap_item_id: i32, mount_index: i32) -> CardPlayerData {
    CardPlayerData::new(scrap_item_id, mount_index, true)
}

crate::by_value!(TexasHoldEm, Self::default(), {
    dealer_index => "dealerIndex", last_action => "<LastAction>k__BackingField",
    last_action_target => "<LastActionTarget>k__BackingField", last_action_value => "<LastActionValue>k__BackingField",
    biggest_raise_this_turn => "<BiggestRaiseThisTurn>k__BackingField",
});

#[crate::probe::methods]
impl TexasHoldEm {
    /// port: Facepunch.CardGames.TexasHoldEmController.get_LastAction
    #[crate::probe::hit]
    pub fn last_action(&self) -> i32 {
        self.last_action
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.set_LastAction
    #[crate::probe::hit]
    pub fn set_last_action(&mut self, v: i32) {
        self.last_action = v;
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.get_LastActionTarget
    #[crate::probe::hit]
    pub fn last_action_target(&self) -> u64 {
        self.last_action_target
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.set_LastActionTarget
    #[crate::probe::hit]
    pub fn set_last_action_target(&mut self, v: u64) {
        self.last_action_target = v;
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.get_LastActionValue
    #[crate::probe::hit]
    pub fn last_action_value(&self) -> i32 {
        self.last_action_value
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.set_LastActionValue
    #[crate::probe::hit]
    pub fn set_last_action_value(&mut self, v: i32) {
        self.last_action_value = v;
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.get_BiggestRaiseThisTurn
    #[crate::probe::hit]
    pub fn biggest_raise_this_turn(&self) -> i32 {
        self.biggest_raise_this_turn
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.set_BiggestRaiseThisTurn
    #[crate::probe::hit]
    pub fn set_biggest_raise_this_turn(&mut self, v: i32) {
        self.biggest_raise_this_turn = v;
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.ClearLastAction
    #[crate::probe::hit]
    pub fn clear_last_action(&mut self) {
        self.last_action = poker_input::NONE;
        self.last_action_target = 0;
        self.last_action_value = 0;
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.Save — base, then dealer, raise, last action
    /// and community cards; the last action is cleared once sent.
    #[crate::probe::hit]
    pub fn save(&mut self, env: &dyn CardControllerEnv, sync: &mut CardGame) {
        self.base.save(env, sync);
        sync.texas_hold_em = Some(Box::new(CardGameTexasHoldEm {
            dealer_index: self.dealer_index,
            biggest_raise_this_turn: self.biggest_raise_this_turn,
            community_cards: self.community_cards.iter().map(|&c| card_index(Some(c))).collect(),
        }));
        sync.last_action_id = self.last_action;
        sync.last_action_target = self.last_action_target;
        sync.last_action_value = self.last_action_value;
        self.clear_last_action();
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.GetCurrentBet — the round's highest `betThisTurn` (≥ 0).
    #[crate::probe::hit]
    pub fn get_current_bet(&self) -> i32 {
        self.base.player_data().iter().filter(|p| p.has_user_in_current_round()).fold(0, |m, p| m.max(p.bet_this_turn))
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.GetCurrentMinRaise
    #[crate::probe::hit]
    pub fn get_current_min_raise(&self, player: &CardPlayerData) -> i32 {
        10.max(self.get_current_bet() - player.bet_this_turn + self.biggest_raise_this_turn)
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.TryGetDealer
    #[crate::probe::hit]
    pub fn try_get_dealer(&self) -> Option<usize> {
        self.base.to_card_player_data(self.dealer_index, true)
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.TryGetSmallBlind — heads-up: the dealer.
    #[crate::probe::hit]
    pub fn try_get_small_blind(&self) -> Option<usize> {
        let rel = if self.base.num_players_in_game() < 3 { self.dealer_index } else { self.dealer_index + 1 };
        self.base.to_card_player_data(rel, true)
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.TryGetBigBlind
    #[crate::probe::hit]
    pub fn try_get_big_blind(&self) -> Option<usize> {
        let rel = if self.base.num_players_in_game() < 3 { self.dealer_index + 1 } else { self.dealer_index + 2 };
        self.base.to_card_player_data(rel, true)
    }

    /// port: Facepunch.CardGames.TexasHoldEmController.GetFirstPlayerRelIndex — heads-up the dealer opens.
    #[crate::probe::hit]
    pub fn get_first_player_rel_index(&self, start_of_round: bool) -> i32 {
        let n = self.base.num_players_in_game();
        if start_of_round && n == 2 {
            return self.dealer_index;
        }
        // TODO(exact): n == 0 throws DivideByZeroException in vanilla
        if n == 0 { 0 } else { (self.dealer_index + 1) % n }
    }
}

/// port: Facepunch.CardGames.TexasHoldEmController.InputsToList — set flags in declaration order.
#[crate::probe::hit]
pub fn inputs_to_list(available_inputs: i32) -> Vec<i32> {
    use poker_input::*;
    [FOLD, CALL, ALL_IN, CHECK, RAISE, BET, REVEAL_HAND].into_iter().filter(|&o| (available_inputs as u32) & (o as u32) == o as u32).collect()
}
