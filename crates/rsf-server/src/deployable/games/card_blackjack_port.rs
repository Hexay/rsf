//! `Facepunch.CardGames.BlackjackController`'s state, card values and save, and `CardPlayerDataBlackjack`. Players'
//! inputs: card_blackjack_input_port; dealing and results: card_blackjack_deal_port.

use rsf_proto::generated::protobuf::{CardGame, CardGameBlackjack, CardGameBlackjackCardPlayer};

use super::card_data_port::CardPlayerData;
use super::card_deck_port::{PlayingCard, card_index};

/// `BlackjackController.BlackjackInputOption` flags.
pub mod blackjack_input {
    pub const NONE: i32 = 0;
    pub const SUBMIT_BET: i32 = 1;
    pub const HIT: i32 = 2;
    pub const STAND: i32 = 4;
    pub const SPLIT: i32 = 8;
    pub const DOUBLE_DOWN: i32 = 0x10;
    pub const INSURANCE: i32 = 0x20;
    pub const MAX_BET: i32 = 0x40;
    pub const ABANDON: i32 = 0x80;
    pub const ALL: [i32; 9] = [NONE, SUBMIT_BET, HIT, STAND, SPLIT, DOUBLE_DOWN, INSURANCE, MAX_BET, ABANDON];
}

/// `Rank.Ace`
pub const ACE: i32 = 12;
pub const NUM_DECKS: i32 = 10;

pub type Hand = Vec<Option<PlayingCard>>;

/// `BlackjackController`'s own state; its base and last action are the table's shared ones.
#[derive(Debug, Clone, Default)]
pub struct Blackjack {
    pub dealer_cards: Hand,
}

/// `CardPlayerDataBlackjack`'s own state.
#[derive(Debug, Clone, Default)]
pub struct BlackjackSeat {
    pub split_cards: Hand,
    pub split_bet_this_round: i32,
    pub insurance_bet_this_round: i32,
    pub playing_split_cards: bool,
}

/// `BlackjackController.CardsValueMode`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardsValueMode {
    Low,
    High,
}

/// port: Facepunch.CardGames.BlackjackController.GetCardValue
#[crate::probe::hit]
pub fn get_card_value(card: PlayingCard, mode: CardsValueMode) -> i32 {
    match card.rank {
        r if r <= 8 => r + 2,
        r if r <= 11 => 10,
        _ if mode == CardsValueMode::High => 11,
        _ => 1,
    }
}

/// port: Facepunch.CardGames.BlackjackController.GetCardsValue — only the first ace can count high.
#[crate::probe::hit]
pub fn get_cards_value(cards: &[Option<PlayingCard>], mut mode: CardsValueMode) -> i32 {
    let mut n = 0;
    for &card in cards.iter().flatten() {
        n += get_card_value(card, mode);
        if card.rank == ACE {
            mode = CardsValueMode::Low;
        }
    }
    n
}

/// port: Facepunch.CardGames.BlackjackController.GetOptimalCardsValue
#[crate::probe::hit]
pub fn get_optimal_cards_value(cards: &[Option<PlayingCard>]) -> i32 {
    let high = get_cards_value(cards, CardsValueMode::High);
    if high <= 21 { high } else { get_cards_value(cards, CardsValueMode::Low) }
}

/// port: Facepunch.CardGames.BlackjackController.Has21
#[crate::probe::hit]
pub fn has_21(cards: &[Option<PlayingCard>]) -> bool {
    get_optimal_cards_value(cards) == 21
}

/// port: Facepunch.CardGames.BlackjackController.HasBlackjack
#[crate::probe::hit]
pub fn has_blackjack(cards: &[Option<PlayingCard>]) -> bool {
    get_cards_value(cards, CardsValueMode::High) == 21 && cards.len() == 2
}

/// port: Facepunch.CardGames.BlackjackController.HasBusted
#[crate::probe::hit]
pub fn has_busted(cards: &[Option<PlayingCard>]) -> bool {
    get_cards_value(cards, CardsValueMode::Low) > 21
}

/// port: Facepunch.CardGames.BlackjackController.HasAnyAces
#[crate::probe::hit]
pub fn has_any_aces(cards: &[Option<PlayingCard>]) -> bool {
    cards.iter().flatten().any(|c| c.rank == ACE)
}

/// port: Facepunch.CardGames.BlackjackController.ResultsToInt
#[crate::probe::hit]
pub fn results_to_int(main: i32, split: i32, insurance_payout: i32) -> i32 {
    main + 10 * split + 100 * insurance_payout
}

impl Blackjack {
    /// port: Facepunch.CardGames.BlackjackController.Save — the dealer's cards, the first one hidden during a round. The
    /// rest is the caller's.
    #[crate::probe::hit]
    pub fn save(&self, active_round: bool, seats: &[CardPlayerData], sync: &mut CardGame) {
        let dealer = self.dealer_cards.iter().enumerate();
        sync.blackjack = Some(Box::new(CardGameBlackjack {
            dealer_cards: dealer.map(|(i, &c)| if active_round && i == 0 { -1 } else { card_index(c) }).collect(),
            players: seats.iter().filter_map(CardPlayerData::save_blackjack).collect(),
        }));
    }
}

impl CardPlayerData {
    /// port: Facepunch.CardGames.BlackjackController.GetNewCardPlayerData — `new CardPlayerDataBlackjack`.
    #[crate::probe::hit]
    pub fn new_blackjack(scrap_item_id: i32, mount_index: i32) -> Self {
        let mut p = Self::new(scrap_item_id, mount_index, true);
        p.blackjack = Some(BlackjackSeat::default());
        p
    }

    /// port: Facepunch.CardGames.CardPlayerDataBlackjack.Save — the part after its base.
    #[crate::probe::hit]
    fn save_blackjack(&self) -> Option<CardGameBlackjackCardPlayer> {
        let b = self.blackjack.as_ref()?;
        Some(CardGameBlackjackCardPlayer {
            split_cards: b.split_cards.iter().map(|&c| if self.send_card_details() { card_index(c) } else { -1 }).collect(),
            split_bet_this_round: b.split_bet_this_round,
            insurance_bet_this_round: b.insurance_bet_this_round,
            playing_split_cards: b.playing_split_cards,
        })
    }

    pub fn has_split(&self) -> bool {
        self.blackjack.as_ref().is_some_and(|b| !b.split_cards.is_empty())
    }

    /// port: Facepunch.CardGames.CardPlayerDataBlackjack.TrySwitchToSplitHand
    /// port: Facepunch.CardGames.CardPlayerDataBlackjack.SwapSplitCardsWithMain — cards and bets change places.
    #[crate::probe::hit]
    pub fn try_switch_to_split_hand(&mut self) -> bool {
        let Some(b) = self.blackjack.as_mut().filter(|b| !b.split_cards.is_empty() && !b.playing_split_cards) else { return false };
        std::mem::swap(&mut self.cards, &mut b.split_cards);
        std::mem::swap(&mut self.bet_this_round, &mut b.split_bet_this_round);
        b.playing_split_cards = true;
        true
    }
}
