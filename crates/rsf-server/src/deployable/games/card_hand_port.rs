//! `PokerEvaluator.PokerLib`: a hand's score, 1 (royal flush) to 7462 (seven high). Vanilla reads it from tables;
//! the score is the hand's place among all distinct hands, so it is counted here.

use super::card_deck_port::PlayingCard;

fn choose(n: i32, k: i32) -> i32 {
    if n < k { 0 } else { (0..k).fold(1, |acc, i| acc * (n - i) / (i + 1)) }
}

/// How many sets of as many ranks lie below `ranks` (highest first).
fn below(ranks: &[i32]) -> i32 {
    ranks.iter().zip((1..=ranks.len() as i32).rev()).map(|(&r, k)| choose(r, k)).sum()
}

/// The place of `ranks` (highest first) among the sets of `n` ranks, best first.
fn place(ranks: &[i32], n: i32) -> i32 {
    choose(n, ranks.len() as i32) - 1 - below(ranks)
}

/// `ranks` renumbered as if the ranks in `used` did not exist.
fn without(ranks: &[i32], used: &[i32]) -> Vec<i32> {
    ranks.iter().map(|&r| r - used.iter().filter(|&&u| u < r).count() as i32).collect()
}

/// The straight's place (0 = ace high, 9 = the wheel).
fn straight(ranks: &[i32]) -> Option<i32> {
    match ranks {
        [12, 3, 2, 1, 0] => Some(9),
        [hi, .., lo] if hi - lo == 4 => Some(12 - hi),
        _ => None,
    }
}

/// Five distinct ranks without a straight: straights take no place.
fn high_card(ranks: &[i32]) -> i32 {
    let mine = below(ranks);
    let ahead = (4..13).map(|t| [t, t - 1, t - 2, t - 3, t - 4]).chain([[12, 3, 2, 1, 0]]).filter(|s| below(s) > mine).count();
    place(ranks, 13) - ahead as i32
}

/// port: PokerEvaluator.PokerLib.Eval5Cards
#[crate::probe::hit]
pub fn eval5(cards: [PlayingCard; 5]) -> u16 {
    let mut groups: Vec<(i32, i32)> = Vec::new();
    for c in cards {
        match groups.iter_mut().find(|g| g.1 == c.rank) {
            Some(g) => g.0 += 1,
            None => groups.push((1, c.rank)),
        }
    }
    groups.sort_unstable_by(|a, b| b.cmp(a));
    let ranks: Vec<i32> = groups.iter().map(|g| g.1).collect();
    let flush = cards.iter().all(|c| c.suit == cards[0].suit);
    let score = match (groups[0].0, groups.get(1).map_or(0, |g| g.0)) {
        (4, _) => 11 + (12 - ranks[0]) * 12 + place(&without(&ranks[1..], &ranks[..1]), 12),
        (3, 2) => 167 + (12 - ranks[0]) * 12 + place(&without(&ranks[1..], &ranks[..1]), 12),
        (3, _) => 1610 + (12 - ranks[0]) * 66 + place(&without(&ranks[1..], &ranks[..1]), 12),
        (2, 2) => 2468 + place(&ranks[..2], 13) * 11 + place(&without(&ranks[2..], &ranks[..2]), 11),
        (2, _) => 3326 + (12 - ranks[0]) * 220 + place(&without(&ranks[1..], &ranks[..1]), 12),
        _ => match (straight(&ranks), flush) {
            (Some(s), true) => 1 + s,
            (Some(s), false) => 1600 + s,
            (None, true) => 323 + high_card(&ranks),
            (None, false) => 6186 + high_card(&ranks),
        },
    };
    score as u16
}

/// port: Facepunch.CardGames.TexasHoldEmController.EvaluatePokerHand — the best five of five or seven cards; 0 for
/// another count.
#[crate::probe::hit]
pub fn evaluate_poker_hand(cards: &[PlayingCard]) -> u16 {
    if cards.len() != 5 && cards.len() != 7 {
        return 0;
    }
    let mut best = u16::MAX;
    for mask in (0u32..1 << cards.len()).filter(|m| m.count_ones() == 5) {
        let mut five = [cards[0]; 5];
        for (slot, c) in five.iter_mut().zip(cards.iter().enumerate().filter(|(i, _)| mask >> i & 1 == 1)) {
            *slot = *c.1;
        }
        best = best.min(eval5(five));
    }
    best
}
