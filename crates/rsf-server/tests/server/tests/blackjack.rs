//! A blackjack machine through its RPCs: bets, hit, stand, split, double down, insurance, payouts, timeouts, leaving, and
//! what kills or empties a card table.

use super::card_table::{INPUT, LEAVE, MACHINE, PLAY, Poker, TABLE};
use crate::conn::convars::ConsoleVars;
use crate::deployable::games::card_blackjack_port::blackjack_input::*;
use crate::deployable::games::card_controller_port::CardGameState;
use crate::deployable::games::card_deck_port::get_card;
use crate::deployable::games::card_host::{CardTable, post_server_load};
use crate::loot::LootInventory;
use crate::vehicle::mount::Mounted;

const VARS: &str = r#"[{"fullName":"blackjackmachine.maxbet","current":"500","type":"Int32","flags":["ServerAdmin"],"variable":true}]"#;

/// The next cards by rank, first drawn first.
fn stack(p: &mut Poker, ranks: &str) {
    let cards = ranks.chars().rev().filter(|c| *c != ' ').map(|c| get_card(0, "23456789TJQKA".find(c).unwrap() as i32)).collect();
    let table = p.table;
    p.w().get_mut::<CardTable>(table).unwrap().deck.cards = cards;
}

fn act(p: &mut Poker, input: i32) {
    p.rpc(0, INPUT, &[input, 0]);
}

/// Player 0 alone with 200 chips, `bet` placed and the cards dealt: player, dealer (hidden), player, dealer.
fn dealt(bet: i32, ranks: &str) -> Poker {
    let mut p = Poker::at(MACHINE, 200);
    p.rpc(0, PLAY, &[]);
    assert_eq!((p.state(), inputs(&p)), (CardGameState::InGameRound, SUBMIT_BET | MAX_BET));
    stack(&mut p, ranks);
    p.rpc(0, INPUT, &[SUBMIT_BET, bet]);
    assert_eq!((p.chips(), inputs(&p)), ([200 - bet, 200, bet], NONE));
    p.f.wait(1.1);
    p
}

fn inputs(p: &Poker) -> i32 {
    p.t().game.base.player_data()[0].available_inputs
}

/// Until the results: `(chips of player 0, winnings, result code)`.
fn result(p: &mut Poker) -> (i32, i32, i32) {
    for _ in 0..20 {
        if p.state() == CardGameState::InGameBetweenRounds {
            break;
        }
        p.f.wait(1.1);
    }
    assert_eq!((p.state(), p.chips()[2]), (CardGameState::InGameBetweenRounds, 0));
    let r = &p.t().game.base.result_info().results;
    assert_eq!(r.len(), 1);
    (p.chips()[0], r[0].winnings, r[0].result_code)
}

#[test]
fn standing_on_more_than_the_dealer_wins_the_bet() {
    let mut p = dealt(50, "T T 9 8");
    assert_eq!(inputs(&p), STAND | HIT | DOUBLE_DOWN);
    let s = p.saved(false);
    let b = s.blackjack.unwrap();
    assert_eq!((b.dealer_cards, s.players[0].cards.len(), s.pot, s.texas_hold_em.is_some()), (vec![-1, 6], 2, 50, false));
    act(&mut p, STAND);
    assert_eq!(p.state(), CardGameState::InGameRoundEnding);
    assert_eq!(p.saved(false).blackjack.unwrap().dealer_cards, [8, 6]);
    assert_eq!(result(&mut p), (250, 50, 4));
    p.f.wait(4.1);
    assert_eq!(p.state(), CardGameState::InGameRound);
}

#[test]
fn the_dealer_draws_below_17_and_busts() {
    let mut p = dealt(50, "T 6 2 T T");
    act(&mut p, STAND);
    assert_eq!(result(&mut p), (250, 50, 4));
    assert_eq!(p.t().blackjack.as_ref().unwrap().dealer_cards.len(), 3);
}

/// Soft 17 (an ace as 11) draws, soft 18 stands.
#[test]
fn the_dealer_draws_on_a_soft_17() {
    for (ranks, cards) in [("T 6 9 A 2", 3), ("T 7 9 A 2", 2)] {
        let mut p = dealt(50, ranks);
        act(&mut p, STAND);
        result(&mut p);
        assert_eq!(p.t().blackjack.as_ref().unwrap().dealer_cards.len(), cards, "{ranks}");
    }
}

#[test]
fn a_dealt_blackjack_pays_three_to_two_rounded_down_without_a_turn() {
    let mut p = dealt(25, "A 9 K 9");
    assert_eq!(result(&mut p), (237, 37, 5));
}

#[test]
fn a_bust_ends_the_round_without_the_dealer() {
    let mut p = dealt(50, "T 6 6 6 T");
    act(&mut p, HIT);
    assert_eq!(result(&mut p), (150, -50, 1));
    assert_eq!(p.t().blackjack.as_ref().unwrap().dealer_cards.len(), 2);
}

#[test]
fn equal_hands_give_the_bet_back() {
    let mut p = dealt(50, "T T 8 8");
    act(&mut p, STAND);
    assert_eq!(result(&mut p), (200, 0, 3));
}

#[test]
fn a_split_plays_both_hands_and_the_first_can_double() {
    let mut p = dealt(20, "8 T 8 7 3 T T");
    assert_eq!(inputs(&p), STAND | HIT | SPLIT | DOUBLE_DOWN);
    act(&mut p, SPLIT);
    assert_eq!((p.chips(), inputs(&p) & SPLIT), ([160, 200, 40], NONE));
    let own = |p: &Poker| {
        let b = p.saved(false).blackjack.unwrap().players.swap_remove(0);
        (b.split_cards, b.split_bet_this_round, b.playing_split_cards)
    };
    assert_eq!(own(&p), (vec![6, 8], 20, false));
    act(&mut p, DOUBLE_DOWN);
    assert_eq!(p.chips(), [140, 200, 60]);
    assert_eq!(own(&p), (vec![6, 1, 8], 40, true));
    assert_eq!(p.state(), CardGameState::InGameRound);
    act(&mut p, STAND);
    assert_eq!(result(&mut p), (260, 60, 44));
}

#[test]
fn split_aces_get_one_card_each() {
    let mut p = dealt(20, "A T A 7 T 9");
    act(&mut p, SPLIT);
    assert_eq!(p.state(), CardGameState::InGameRoundEnding);
    assert_eq!(result(&mut p), (250, 50, 54));
}

#[test]
fn insurance_pays_back_three_times_on_the_dealers_blackjack() {
    let mut p = dealt(51, "9 T 9 A");
    assert_eq!(inputs(&p) & INSURANCE, INSURANCE);
    act(&mut p, INSURANCE);
    assert_eq!((p.chips(), inputs(&p) & INSURANCE), ([124, 200, 76], NONE));
    assert_eq!(p.saved(false).blackjack.unwrap().players[0].insurance_bet_this_round, 25);
    act(&mut p, STAND);
    assert_eq!(result(&mut p), (199, -1, 7502));

    let mut p = dealt(50, "T 5 9 A 2");
    act(&mut p, INSURANCE);
    act(&mut p, STAND);
    assert_eq!(result(&mut p), (225, 25, 4), "18 against 19: the insurance is lost");
}

#[test]
fn a_bet_outside_the_limits_is_refused_and_maxbet_caps_the_largest() {
    let mut p = Poker::at(MACHINE, 200);
    p.rpc(0, PLAY, &[]);
    p.w().insert_resource(ConsoleVars::from_json(VARS).unwrap());
    p.w().resource_mut::<ConsoleVars>().set("blackjackmachine.maxbet", "30");
    for (input, value) in [(SUBMIT_BET, 4), (SUBMIT_BET, 31), (HIT, 0), (STAND, 0), (3, 10)] {
        p.rpc(0, INPUT, &[input, value]);
        assert_eq!(p.chips(), [200, 200, 0], "{input} {value}");
    }
    act(&mut p, MAX_BET);
    assert_eq!(p.chips(), [170, 200, 30]);
    p.w().resource_mut::<ConsoleVars>().set("blackjackmachine.maxbet", "1");
    assert_eq!(p.w().resource::<ConsoleVars>().get("blackjackmachine.maxbet"), Some("25"));
}

#[test]
fn a_silent_player_bets_the_minimum_and_stands() {
    let mut p = Poker::at(MACHINE, 200);
    p.rpc(0, PLAY, &[]);
    stack(&mut p, "8 T 8 9");
    p.f.wait(30.5);
    assert_eq!(p.chips(), [195, 200, 5]);
    p.f.wait(1.1);
    p.f.wait(30.5);
    assert_eq!(result(&mut p), (195, -5, 2));
}

#[test]
fn a_silent_player_without_chips_is_out() {
    let mut p = Poker::at(MACHINE, 200);
    p.rpc(0, PLAY, &[]);
    let s = p.storages[0];
    p.w().get_mut::<LootInventory>(s).unwrap().0.items.clear();
    p.f.wait(30.5);
    assert_eq!((p.state(), p.t().game.base.player_data()[0].user_id()), (CardGameState::NotPlaying, 0));
}

#[test]
fn the_last_player_leaving_ends_the_game_and_the_bet_stays() {
    let mut p = dealt(50, "T T 2 8");
    p.rpc(0, LEAVE, &[]);
    assert_eq!((p.state(), p.chips()), (CardGameState::NotPlaying, [150, 200, 50]));
    assert!(p.t().blackjack.as_ref().unwrap().dealer_cards.is_empty());
    p.f.wait(31.0);
    assert_eq!(p.state(), CardGameState::NotPlaying);
}

/// Player 1 joins a game in progress, is in from the next round on, and stands up in it.
#[test]
fn a_player_standing_up_in_a_round_leaves_the_other_playing() {
    let mut p = dealt(50, "T T 9 8");
    p.rpc(1, PLAY, &[]);
    act(&mut p, STAND);
    result(&mut p);
    p.f.wait(4.1);
    // player 0, player 1, dealer, twice
    stack(&mut p, "T 5 T 9 5 8");
    p.rpc(0, INPUT, &[SUBMIT_BET, 50]);
    assert!(p.t().blackjack.as_ref().unwrap().dealer_cards.is_empty(), "waits for player 1's bet");
    p.rpc(1, INPUT, &[SUBMIT_BET, 20]);
    p.f.wait(1.1);
    let before = p.carried(1);
    p.stand_up(1);
    assert_eq!((p.carried(1) - before, p.chips(), p.state()), (180, [200, 0, 70], CardGameState::InGameRound));
    act(&mut p, STAND);
    assert_eq!(result(&mut p), (300, 50, 4));
}

/// Both turn timers run out in one frame; player 0's stand ends the turns, which cancels player 1's (done since the deal).
#[test]
fn a_timer_cancelled_in_its_own_frame_does_not_put_a_player_out() {
    let mut p = Poker::at(MACHINE, 200);
    let s = p.storages[0];
    let chips = std::mem::take(&mut p.w().get_mut::<LootInventory>(s).unwrap().0.items);
    p.rpc(0, PLAY, &[]);
    p.w().get_mut::<LootInventory>(s).unwrap().0.items = chips;
    p.rpc(1, PLAY, &[]);
    stack(&mut p, "T A T 9 K 7");
    p.f.wait(30.5);
    p.f.wait(1.1);
    p.f.wait(30.5);
    assert_eq!(p.state(), CardGameState::InGameRoundEnding);
    assert!(p.t().game.base.player_data().iter().all(|s| s.has_user_in_current_round()));
}

/// Vanilla looks at the start of a round: timeouts keep the game going, but are no action of the player.
#[test]
fn players_idle_for_240_seconds_are_stood_up_with_their_chips_before_the_next_round() {
    for prefab in [MACHINE, TABLE] {
        let mut p = Poker::at(prefab, 200);
        p.rpc(0, PLAY, &[]);
        p.rpc(1, PLAY, &[]);
        let seated = |p: &Poker| p.players.iter().filter(|&&e| p.f.h.sim.world().get::<Mounted>(e).is_some()).count();
        let mut last = [0; 3];
        let stood_up = (1..400).find(|_| {
            last = p.chips();
            p.f.wait(1.0);
            seated(&p) < 2
        });
        assert!(stood_up.is_some_and(|s| s > 240), "{prefab:x}: {stood_up:?}");
        assert_eq!((seated(&p), p.state(), p.chips()), (0, CardGameState::NotPlaying, [0; 3]), "{prefab:x}");
        assert!(last[0] > 0 && last[1] > 0);
        assert_eq!([p.carried(0), p.carried(1), 0], last, "{prefab:x}");
    }
}

#[test]
fn a_destroyed_machine_gives_back_every_bet_of_the_round() {
    let mut p = dealt(20, "8 T 8 7 3 T T");
    act(&mut p, SPLIT);
    let table = p.table;
    crate::entity::kill::kill(p.w(), table);
    assert_eq!(p.carried(0), 200);
}

#[test]
fn a_destroyed_poker_table_gives_back_the_blinds() {
    let mut p = Poker::at(TABLE, 200);
    p.rpc(0, PLAY, &[]);
    p.rpc(1, PLAY, &[]);
    let (pot, table) = (p.chips()[2], p.table);
    crate::entity::kill::kill(p.w(), table);
    assert_eq!((pot, p.carried(0), p.carried(1)), (15, 200, 200));
}

#[test]
fn a_table_that_lost_a_seat_storage_dies_after_loading() {
    let mut p = Poker::at(MACHINE, 0);
    let (table, storage) = (p.table, p.storages[1]);
    post_server_load(p.w());
    p.f.wait(0.5);
    assert!(p.w().get_entity(table).is_ok());
    crate::entity::kill::kill(p.w(), storage);
    post_server_load(p.w());
    p.f.wait(0.5);
    assert!(p.w().get_entity(table).is_err());
}
