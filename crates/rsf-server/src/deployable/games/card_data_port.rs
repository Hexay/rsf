//! `Facepunch.CardGames.CardPlayerData`.
//! A seat's storage and the global invoke handler are the table's ([`CardTableEnv`]).

use rsf_proto::generated::protobuf::{CardGame, CardGameCardPlayer};

use super::card_blackjack_port::BlackjackSeat;
use super::card_deck_port::{PlayingCard, card_index};

/// What a seat needs from its table.
pub trait CardTableEnv {
    /// `getStorage(mountIndex).inventory.GetAmount(scrapItemID, onlyUsableAmounts: true)`; `None`: no storage.
    fn storage_scrap(&self, mount_index: i32, item_id: i32) -> Option<i32>;
    /// `Time.unscaledTime`
    fn unscaled_time(&self) -> f32;
    /// `InvokeHandler.Instance.CancelInvoke(TimeoutTurn)` for this seat.
    fn cancel_turn_timer(&mut self, mount_index: i32);
}

/// `CardPlayerData.CardPlayerState`
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[repr(i32)]
pub enum CardPlayerState {
    #[default]
    None = 0,
    WantsToPlay = 1,
    InGame = 2,
    InCurrentRound = 3,
}

/// `Facepunch.CardGames.CardPlayerData` (server side).
#[derive(Debug, Clone, Default)]
pub struct CardPlayerData {
    pub cards: Vec<Option<PlayingCard>>,
    pub mount_index: i32,
    pub is_server: bool,
    pub available_inputs: i32,
    pub bet_this_round: i32,
    pub bet_this_turn: i32,
    pub final_score: i32,
    pub last_action_time: f32,
    pub remaining_to_pay_out: i32,
    pub scrap_item_id: i32,
    pub(super) user_id: u64,
    pub(super) state: CardPlayerState,
    pub(super) left_round_early: bool,
    pub(super) send_card_details: bool,
    has_completed_turn: bool,
    /// Set: a `CardPlayerDataBlackjack`.
    pub blackjack: Option<BlackjackSeat>,
}

impl CardPlayerData {
    /// `new CardPlayerData(scrapItemID, getStorage, mountIndex, isServer)`
    pub fn new(scrap_item_id: i32, mount_index: i32, is_server: bool) -> Self {
        CardPlayerData { scrap_item_id, mount_index, is_server, ..Default::default() }
    }

    /// port: Facepunch.CardGames.CardPlayerData.get_UserID
    #[crate::probe::hit]
    pub fn user_id(&self) -> u64 {
        self.user_id
    }

    /// port: Facepunch.CardGames.CardPlayerData.get_State
    #[crate::probe::hit]
    pub fn state(&self) -> CardPlayerState {
        self.state
    }

    /// port: Facepunch.CardGames.CardPlayerData.get_LeftRoundEarly
    #[crate::probe::hit]
    pub fn left_round_early(&self) -> bool {
        self.left_round_early
    }

    /// port: Facepunch.CardGames.CardPlayerData.get_SendCardDetails
    #[crate::probe::hit]
    pub fn send_card_details(&self) -> bool {
        self.send_card_details
    }

    /// port: Facepunch.CardGames.CardPlayerData.get_hasCompletedTurn
    #[crate::probe::hit]
    pub fn has_completed_turn(&self) -> bool {
        self.has_completed_turn
    }

    /// port: Facepunch.CardGames.CardPlayerData.get_HasUser
    #[crate::probe::hit]
    pub fn has_user(&self) -> bool {
        self.state >= CardPlayerState::WantsToPlay
    }

    /// port: Facepunch.CardGames.CardPlayerData.get_HasUserInGame
    #[crate::probe::hit]
    pub fn has_user_in_game(&self) -> bool {
        self.state >= CardPlayerState::InGame
    }

    /// port: Facepunch.CardGames.CardPlayerData.get_HasUserInCurrentRound
    #[crate::probe::hit]
    pub fn has_user_in_current_round(&self) -> bool {
        self.state == CardPlayerState::InCurrentRound
    }

    /// port: Facepunch.CardGames.CardPlayerData.get_HasAvailableInputs
    #[crate::probe::hit]
    pub fn has_available_inputs(&self) -> bool {
        self.available_inputs > 0
    }

    /// port: Facepunch.CardGames.CardPlayerData.get_AllCardsAreKnown — false with no cards.
    #[crate::probe::hit]
    pub fn all_cards_are_known(&self) -> bool {
        !self.cards.is_empty() && self.cards.iter().all(Option::is_some)
    }

    /// port: Facepunch.CardGames.CardPlayerData.GetStorage — the seat's `mountIndex` (the env's storage lookup).
    #[crate::probe::hit]
    pub fn get_storage(&self) -> i32 {
        self.mount_index
    }

    /// port: Facepunch.CardGames.CardPlayerData.GetScrapAmount — usable scrap in the seat's storage; 0 without one (logged).
    #[crate::probe::hit]
    pub fn get_scrap_amount(&self, env: &dyn CardTableEnv) -> i32 {
        if self.is_server {
            return env.storage_scrap(self.get_storage(), self.scrap_item_id).unwrap_or(0);
        }
        0
    }

    /// port: Facepunch.CardGames.CardPlayerData.GetTotalBetThisRound
    /// port: Facepunch.CardGames.CardPlayerDataBlackjack.GetTotalBetThisRound
    #[crate::probe::hit]
    pub fn get_total_bet_this_round(&self) -> i32 {
        self.bet_this_round + self.blackjack.as_ref().map_or(0, |b| b.split_bet_this_round + b.insurance_bet_this_round)
    }

    /// port: Facepunch.CardGames.CardPlayerData.SetHasCompletedTurn — not acted: the turn's bet resets.
    #[crate::probe::hit]
    pub fn set_has_completed_turn(&mut self, has_acted: bool) {
        self.has_completed_turn = has_acted;
        if !has_acted {
            self.bet_this_turn = 0;
        }
    }

    /// port: Facepunch.CardGames.CardPlayerData.HasBeenIdleFor
    #[crate::probe::hit]
    pub fn has_been_idle_for(&self, env: &dyn CardTableEnv, seconds: i32) -> bool {
        self.has_user_in_game() && f64::from(env.unscaled_time()) > f64::from(self.last_action_time) + f64::from(seconds as f32)
    }

    /// port: Facepunch.CardGames.CardPlayerData.AddUser
    #[crate::probe::hit]
    pub fn add_user(&mut self, env: &dyn CardTableEnv, user_id: u64) {
        self.clear_all_data();
        self.user_id = user_id;
        self.state = CardPlayerState::WantsToPlay;
        self.last_action_time = env.unscaled_time();
    }

    /// port: Facepunch.CardGames.CardPlayerData.ClearAllData
    #[crate::probe::hit]
    pub fn clear_all_data(&mut self) {
        self.user_id = 0;
        self.available_inputs = 0;
        self.state = CardPlayerState::None;
        self.clear_per_round_data();
    }

    /// port: Facepunch.CardGames.CardPlayerData.JoinRound
    #[crate::probe::hit]
    pub fn join_round(&mut self) {
        if self.has_user() {
            self.state = CardPlayerState::InCurrentRound;
            self.clear_per_round_data();
        }
    }

    /// port: Facepunch.CardGames.CardPlayerData.ClearPerRoundData
    /// port: Facepunch.CardGames.CardPlayerDataBlackjack.ClearPerRoundData
    #[crate::probe::hit]
    pub fn clear_per_round_data(&mut self) {
        self.cards.clear();
        self.bet_this_round = 0;
        self.bet_this_turn = 0;
        self.final_score = 0;
        self.left_round_early = false;
        self.has_completed_turn = false;
        self.send_card_details = false;
        if let Some(b) = &mut self.blackjack {
            *b = BlackjackSeat::default();
        }
    }

    /// port: Facepunch.CardGames.CardPlayerData.LeaveCurrentRound
    /// port: Facepunch.CardGames.CardPlayerDataBlackjack.LeaveCurrentRound
    #[crate::probe::hit]
    pub fn leave_current_round(&mut self, env: &mut dyn CardTableEnv, clear_bets: bool, left_round_early: bool) {
        if !self.has_user_in_current_round() {
            return;
        }
        self.available_inputs = 0;
        self.final_score = 0;
        self.has_completed_turn = false;
        if clear_bets {
            self.bet_this_round = 0;
            self.bet_this_turn = 0;
            if let Some(b) = &mut self.blackjack {
                (b.split_bet_this_round, b.insurance_bet_this_round) = (0, 0);
            }
        }
        self.state = CardPlayerState::InGame;
        self.left_round_early = left_round_early;
        self.cancel_turn_timer(env);
    }

    /// port: Facepunch.CardGames.CardPlayerData.LeaveGame
    /// port: Facepunch.CardGames.CardPlayerDataBlackjack.LeaveGame — asks `HasUserInGame` after its base cleared it, so the
    /// split hand stays.
    #[crate::probe::hit]
    pub fn leave_game(&mut self) {
        if self.has_user_in_game() {
            self.cards.clear();
            self.available_inputs = 0;
            self.final_score = 0;
            self.send_card_details = false;
            self.left_round_early = false;
            self.state = CardPlayerState::WantsToPlay;
        }
    }

    /// port: Facepunch.CardGames.CardPlayerData.EnableSendingCards
    #[crate::probe::hit]
    pub fn enable_sending_cards(&mut self) {
        self.send_card_details = true;
    }

    /// port: Facepunch.CardGames.CardPlayerData.CancelTurnTimer
    #[crate::probe::hit]
    pub fn cancel_turn_timer(&self, env: &mut dyn CardTableEnv) {
        env.cancel_turn_timer(self.mount_index);
    }

    /// port: Facepunch.CardGames.CardPlayerData.Save — cards hidden (-1) until `SendCardDetails`.
    #[crate::probe::hit]
    pub fn save(&self, env: &dyn CardTableEnv, sync: &mut CardGame) {
        sync.players.push(CardGameCardPlayer {
            userid: self.user_id,
            cards: self.cards.iter().map(|&c| if self.send_card_details { card_index(c) } else { -1 }).collect(),
            scrap: self.get_scrap_amount(env),
            state: self.state as i32,
            available_inputs: self.available_inputs,
            bet_this_round: self.bet_this_round,
            bet_this_turn: self.bet_this_turn,
            left_round_early: self.left_round_early,
            send_card_details: self.send_card_details,
        });
    }
}

