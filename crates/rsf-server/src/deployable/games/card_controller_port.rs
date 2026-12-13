//! `Facepunch.CardGames.CardGameController`: seats, playability and index mapping, save. Round
//! flow (start/end round, inputs, pot moves) is not ported. Texas hold'em's own state is
//! card_texas_port. Breadth pass: unwired.

use rsf_proto::generated::protobuf::{CardGame, CardGameRoundResults};

use super::card_data_port::{CardPlayerData, CardTableEnv};

/// The table as its controller sees it.
pub trait CardControllerEnv: CardTableEnv {
    /// `Owner.GetPot()?.inventory.GetAmount(item, onlyUsableAmounts: true)`
    fn pot_scrap(&self, item_id: i32) -> Option<i32>;
    /// `Owner.mountPoints.Count`
    fn mount_point_count(&self) -> usize;
}

/// `CardGameController.CardGameState`
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
#[repr(i32)]
pub enum CardGameState {
    #[default]
    NotPlaying = 0,
    InGameBetweenRounds = 1,
    InGameRound = 2,
    InGameRoundEnding = 3,
}

/// `CardGameController.Playability`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Playability {
    Ok,
    NoPlayer,
    NotEnoughBuyIn,
    TooMuchBuyIn,
    RanOutOfScrap,
    Idle,
}

/// The abstract buy-in limits each game overrides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuyIn {
    pub min_players: i32,
    pub min_buy_in: i32,
    pub max_buy_in: i32,
    pub min_to_play: i32,
}

/// `TexasHoldEmController`'s overrides.
pub const TEXAS_BUY_IN: BuyIn = BuyIn { min_players: 2, min_buy_in: 100, max_buy_in: 1000, min_to_play: 10 };
/// `BlackjackController`'s overrides.
pub const BLACKJACK_BUY_IN: BuyIn = BuyIn { min_players: 1, min_buy_in: 5, max_buy_in: i32::MAX, min_to_play: 5 };

/// `CardGameController` (server side). `owner` is the table's uid.
#[derive(Debug, Clone, Default)]
pub struct CardGameController {
    pub owner: u64,
    pub scrap_item_id: i32,
    pub active_player_index: i32,
    pub is_waiting_between_turns: bool,
    state: CardGameState,
    player_data: Vec<CardPlayerData>,
    result_info: CardGameRoundResults,
}

crate::by_value!(CardGameController, Self::default(), {
    owner => "<Owner>k__BackingField", active_player_index => "activePlayerIndex",
    is_waiting_between_turns => "isWaitingBetweenTurns",
});

#[crate::probe::methods]
impl CardGameController {
    /// `new CardGameController(owner)`: a seat per mount point from `new_player_data(i)`.
    pub fn new(owner: u64, scrap_item_id: i32, env: &dyn CardControllerEnv, new_player_data: impl Fn(i32) -> CardPlayerData) -> Self {
        let mut c = CardGameController { owner, scrap_item_id, ..Default::default() };
        let n = c.max_players_at_table(env);
        c.set_player_data((0..n as i32).map(new_player_data).collect());
        c
    }

    /// port: Facepunch.CardGames.CardGameController.get_Owner
    #[crate::probe::hit]
    pub fn get_owner(&self) -> u64 {
        self.owner
    }

    /// port: Facepunch.CardGames.CardGameController.set_Owner
    #[crate::probe::hit]
    pub fn set_owner(&mut self, owner: u64) {
        self.owner = owner;
    }

    /// port: Facepunch.CardGames.CardGameController.get_IsServer
    #[crate::probe::hit]
    pub fn is_server(&self) -> bool {
        true
    }

    /// port: Facepunch.CardGames.CardGameController.get_ScrapItemID
    #[crate::probe::hit]
    pub fn get_scrap_item_id(&self) -> i32 {
        self.scrap_item_id
    }

    /// port: Facepunch.CardGames.CardGameController.get_State
    #[crate::probe::hit]
    pub fn state(&self) -> CardGameState {
        self.state
    }

    pub fn set_state(&mut self, s: CardGameState) {
        self.state = s;
    }

    /// port: Facepunch.CardGames.CardGameController.get_PlayerData
    #[crate::probe::hit]
    pub fn player_data(&self) -> &[CardPlayerData] {
        &self.player_data
    }

    pub fn player_data_mut(&mut self) -> &mut [CardPlayerData] {
        &mut self.player_data
    }

    /// port: Facepunch.CardGames.CardGameController.set_PlayerData
    #[crate::probe::hit]
    pub fn set_player_data(&mut self, data: Vec<CardPlayerData>) {
        self.player_data = data;
    }

    /// port: Facepunch.CardGames.CardGameController.get_resultInfo
    #[crate::probe::hit]
    pub fn result_info(&self) -> &CardGameRoundResults {
        &self.result_info
    }

    /// port: Facepunch.CardGames.CardGameController.set_resultInfo
    #[crate::probe::hit]
    pub fn set_result_info(&mut self, r: CardGameRoundResults) {
        self.result_info = r;
    }

    /// port: Facepunch.CardGames.CardGameController.get_HasGameInProgress
    #[crate::probe::hit]
    pub fn has_game_in_progress(&self) -> bool {
        self.state >= CardGameState::InGameBetweenRounds
    }

    /// port: Facepunch.CardGames.CardGameController.get_HasRoundInProgressOrEnding
    #[crate::probe::hit]
    pub fn has_round_in_progress_or_ending(&self) -> bool {
        matches!(self.state, CardGameState::InGameRound | CardGameState::InGameRoundEnding)
    }

    /// port: Facepunch.CardGames.CardGameController.get_HasActiveRound
    #[crate::probe::hit]
    pub fn has_active_round(&self) -> bool {
        self.state == CardGameState::InGameRound
    }

    /// port: Facepunch.CardGames.CardGameController.MaxPlayersAtTable
    #[crate::probe::hit]
    pub fn max_players_at_table(&self, env: &dyn CardControllerEnv) -> usize {
        env.mount_point_count()
    }

    /// port: Facepunch.CardGames.CardGameController.GetScrapInPot — 0 without a pot.
    #[crate::probe::hit]
    pub fn get_scrap_in_pot(&self, env: &dyn CardControllerEnv) -> i32 {
        env.pot_scrap(self.scrap_item_id).unwrap_or(0)
    }

    /// port: Facepunch.CardGames.CardGameController.NumPlayersInGame
    #[crate::probe::hit]
    pub fn num_players_in_game(&self) -> i32 {
        self.player_data.iter().filter(|p| p.has_user_in_game()).count() as i32
    }

    /// port: Facepunch.CardGames.CardGameController.NumPlayersInCurrentRound
    #[crate::probe::hit]
    pub fn num_players_in_current_round(&self) -> i32 {
        self.player_data.iter().filter(|p| p.has_user_in_current_round()).count() as i32
    }

    /// port: Facepunch.CardGames.CardGameController.GetPlayabilityStatus
    #[crate::probe::hit]
    pub fn get_playability_status(&self, env: &dyn CardControllerEnv, b: &BuyIn, cpd: &CardPlayerData) -> Playability {
        if !cpd.has_user() {
            return Playability::NoPlayer;
        }
        let scrap = cpd.get_scrap_amount(env);
        if cpd.has_user_in_game() {
            if scrap < b.min_to_play {
                return Playability::RanOutOfScrap;
            }
        } else if scrap < b.min_buy_in {
            return Playability::NotEnoughBuyIn;
        } else if scrap > b.max_buy_in {
            return Playability::TooMuchBuyIn;
        }
        Playability::Ok
    }

    /// port: Facepunch.CardGames.CardGameController.IsAllowedToPlay
    #[crate::probe::hit]
    pub fn is_allowed_to_play(&self, env: &dyn CardControllerEnv, b: &BuyIn, cpd: &CardPlayerData) -> bool {
        self.get_playability_status(env, b, cpd) == Playability::Ok
    }

    /// port: Facepunch.CardGames.CardGameController.NumPlayersAllowedToPlay — `ignore` is a seat index.
    #[crate::probe::hit]
    pub fn num_players_allowed_to_play(&self, env: &dyn CardControllerEnv, b: &BuyIn, ignore: Option<usize>) -> i32 {
        self.player_data.iter().enumerate().filter(|&(i, p)| Some(i) != ignore && self.is_allowed_to_play(env, b, p)).count() as i32
    }

    /// port: Facepunch.CardGames.CardGameController.TryGetCardPlayerData(System.Int32,Facepunch.CardGames.CardPlayerData&)
    #[crate::probe::hit]
    pub fn try_get_card_player_data(&self, index: i32) -> Option<&CardPlayerData> {
        usize::try_from(index).ok().and_then(|i| self.player_data.get(i))
    }

    /// port: Facepunch.CardGames.CardGameController.TryGetCardPlayerData(System.UInt64,Facepunch.CardGames.CardPlayerData&) — the first seat with that user.
    #[crate::probe::hit]
    pub fn try_get_card_player_data_for(&self, user_id: u64) -> Option<usize> {
        self.player_data.iter().position(|p| p.user_id() == user_id)
    }

    /// port: Facepunch.CardGames.CardGameController.IsAtTable(System.UInt64)
    #[crate::probe::hit]
    pub fn is_at_table(&self, user_id: u64) -> bool {
        self.player_data.iter().any(|p| p.user_id() == user_id)
    }

    /// port: Facepunch.CardGames.CardGameController.PlayerIsInGame
    #[crate::probe::hit]
    pub fn player_is_in_game(&self, user_id: u64) -> bool {
        self.player_data.iter().any(|p| p.has_user_in_game() && p.user_id() == user_id)
    }

    /// port: Facepunch.CardGames.CardGameController.RelToAbsIndex — -1 outside a round or past the last player.
    #[crate::probe::hit]
    pub fn rel_to_abs_index(&self, rel_index: i32, include_folded: bool) -> i32 {
        if !self.has_round_in_progress_or_ending() {
            return -1;
        }
        let mut n = 0;
        for (i, p) in self.player_data.iter().enumerate() {
            if if include_folded { p.has_user_in_game() } else { p.has_user_in_current_round() } {
                if n == rel_index {
                    return i as i32;
                }
                n += 1;
            }
        }
        -1
    }

    /// port: Facepunch.CardGames.CardGameController.GameToRoundIndex — 0 outside a round or not found.
    #[crate::probe::hit]
    pub fn game_to_round_index(&self, game_rel_index: i32) -> i32 {
        if !self.has_round_in_progress_or_ending() {
            return 0;
        }
        let (mut game, mut round) = (0, 0);
        for p in &self.player_data {
            if p.has_user_in_current_round() {
                if game == game_rel_index {
                    return round;
                }
                game += 1;
                round += 1;
            } else if p.has_user_in_game() {
                if game == game_rel_index {
                    return round;
                }
                game += 1;
            }
        }
        0
    }

    /// port: Facepunch.CardGames.CardGameController.ToCardPlayerData — the seat index of the
    /// `rel_index`-th (mod count) player in the round (or game).
    #[crate::probe::hit]
    pub fn to_card_player_data(&self, rel_index: i32, include_out_of_round: bool) -> Option<usize> {
        if !self.has_round_in_progress_or_ending() {
            return None;
        }
        let n = if include_out_of_round { self.num_players_in_game() } else { self.num_players_in_current_round() };
        // TODO(exact): n == 0 throws DivideByZeroException in vanilla
        if n == 0 {
            return None;
        }
        let abs = self.rel_to_abs_index(rel_index % n, include_out_of_round);
        self.try_get_card_player_data(abs).map(|_| abs as usize)
    }

    /// port: Facepunch.CardGames.CardGameController.TryGetActivePlayer
    #[crate::probe::hit]
    pub fn try_get_active_player(&self) -> Option<usize> {
        self.to_card_player_data(self.active_player_index, false)
    }

    /// port: Facepunch.CardGames.CardGameController.Save — players, state, active index, pot.
    #[crate::probe::hit]
    pub fn save(&self, env: &dyn CardControllerEnv, sync: &mut CardGame) {
        sync.players = Vec::new();
        sync.state = self.state as i32;
        sync.active_player_index = self.active_player_index;
        for p in &self.player_data {
            p.save(env, sync);
        }
        sync.pot = self.get_scrap_in_pot(env);
    }
}
