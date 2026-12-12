//! `Facepunch.CardGames.PlayingCard` and `StackOfCards`. Breadth pass: unwired.

/// `PlayingCard`: `None` is `PlayingCard.unknownCard` (index -1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlayingCard {
    pub suit: i32,
    pub rank: i32,
}

/// port: Facepunch.CardGames.PlayingCard.GetCard(System.Int32,System.Int32) — `cards[suit * 13 + rank]`.
#[crate::probe::hit]
pub fn get_card(suit: i32, rank: i32) -> PlayingCard {
    let i = suit * 13 + rank;
    // TODO(exact): an index outside 0..52 throws in vanilla
    PlayingCard { suit: i / 13, rank: i % 13 }
}

/// port: Facepunch.CardGames.PlayingCard.GetCard(System.Int32) — -1 is the unknown card.
#[crate::probe::hit]
pub fn get_card_by_index(index: i32) -> Option<PlayingCard> {
    if index == -1 { None } else { Some(get_card(0, index)) }
}

/// port: Facepunch.CardGames.PlayingCard.GetIndex() — -1 for the unknown card.
#[crate::probe::hit]
pub fn card_index(card: Option<PlayingCard>) -> i32 {
    card.map_or(-1, |c| c.suit * 13 + c.rank)
}

/// `StackOfCards`: the top is the list's end.
#[derive(Debug, Clone, Default)]
pub struct StackOfCards {
    pub cards: Vec<PlayingCard>,
}

impl StackOfCards {
    /// `new StackOfCards(numDecks)`: decks in suit/rank order, then `ShuffleDeck`.
    /// `rng(n)` is `RandomNumberGenerator.GetInt32(n)` (crypto RNG, 0..n).
    pub fn new(num_decks: i32, rng: &mut dyn FnMut(i32) -> i32) -> Self {
        let mut cards = Vec::with_capacity(52 * num_decks.max(0) as usize);
        for _ in 0..num_decks {
            for s in 0..4 {
                for r in 0..13 {
                    cards.push(get_card(s, r));
                }
            }
        }
        let mut st = StackOfCards { cards };
        st.shuffle_deck(rng);
        st
    }

    /// port: Facepunch.CardGames.StackOfCards.ShuffleDeck — Fisher-Yates from the end.
    #[crate::probe::hit]
    pub fn shuffle_deck(&mut self, rng: &mut dyn FnMut(i32) -> i32) {
        let mut n = self.cards.len() as i32;
        while n > 1 {
            n -= 1;
            let k = rng(n);
            self.cards.swap(n as usize, k as usize);
        }
    }

    /// port: Facepunch.CardGames.StackOfCards.TryTakeCard
    #[crate::probe::hit]
    pub fn try_take_card(&mut self) -> Option<PlayingCard> {
        self.cards.pop()
    }

    /// port: Facepunch.CardGames.StackOfCards.AddCard — to the bottom.
    #[crate::probe::hit]
    pub fn add_card(&mut self, card: PlayingCard) {
        self.cards.insert(0, card);
    }
}

/// port: Facepunch.CardGames.CardPlayerData.HandToString(System.Collections.Generic.List`1<Facepunch.CardGames.PlayingCard>)
#[crate::probe::hit]
pub fn hand_to_string(cards: &[Option<PlayingCard>]) -> String {
    const RANKS: &[u8] = b"23456789TJQKA";
    const SUITS: [char; 4] = ['\u{2660}', '\u{2665}', '\u{2666}', '\u{2663}'];
    let mut s = String::new();
    for c in cards {
        // the unknown card is Two of Spades
        let c = c.unwrap_or(PlayingCard { suit: 0, rank: 0 });
        s.push(RANKS[c.rank as usize] as char);
        s.push(SUITS[c.suit as usize]);
        s.push(' ');
    }
    s
}
