//! A card table's controller, seats and cards by vanilla name (`watch::Field`, crate::vector): plain objects under `_gameCont`.

use std::sync::atomic::Ordering;

use bevy_ecs::prelude::{Entity, World};
use serde_json::Value;

use super::card_controller_port::CardGameState;
use super::card_data_port::{CardPlayerData, CardPlayerState};
use super::card_deck_port::PlayingCard;
use super::card_host::CardTable;
use crate::probe::{V, inventory};
use crate::vector::Leaf;
use crate::watch::Field;

type Cards = Vec<Option<PlayingCard>>;

fn table(w: &mut World, e: Entity) -> Result<bevy_ecs::prelude::Mut<'_, CardTable>, String> {
    w.get_mut::<CardTable>(e).ok_or_else(|| "no CardTable".into())
}

fn array(v: &Value) -> Result<&Vec<Value>, String> {
    v.as_array().ok_or_else(|| format!("not a list: {v}"))
}

fn game_state(n: i32) -> Result<CardGameState, String> {
    use CardGameState::*;
    [NotPlaying, InGameBetweenRounds, InGameRound, InGameRoundEnding].into_iter().find(|s| *s as i32 == n).ok_or_else(|| format!("no CardGameState {n}"))
}

fn seat_state(n: i32) -> Result<CardPlayerState, String> {
    use CardPlayerState::*;
    [None, WantsToPlay, InGame, InCurrentRound].into_iter().find(|s| *s as i32 == n).ok_or_else(|| format!("no CardPlayerState {n}"))
}

/// The last action once a `Save` sent it: vanilla clears it there, ours at the next update.
fn unsent<T: Default>(c: &CardTable, v: T) -> T {
    if c.action_sent.load(Ordering::Relaxed) { T::default() } else { v }
}

macro_rules! table_fields {
    ($($path:literal: $t:ty, |$c:ident| $read:expr, |$m:ident, $x:ident| $set:expr;)*) => {$(
        inventory::submit! {
            Field {
                path: $path,
                read: |w, e| w.get::<CardTable>(e).map(|$c| Leaf::to_v(&$read, w)),
                set: Some(|w, e, v| {
                    let $x = <$t as Leaf>::from_json(v, w)?;
                    let mut $m = table(w, e)?;
                    $set;
                    Ok(())
                }),
            }
        }
    )*};
}

table_fields! {
    "storageLinked": bool, |c| c.storage_linked, |c, x| c.storage_linked = x;
    "_gameCont.<State>k__BackingField": i32, |c| c.game.base.state() as i32, |c, x| c.game.base.set_state(game_state(x)?);
    "_gameCont.activePlayerIndex": i32, |c| c.game.base.active_player_index, |c, x| c.game.base.active_player_index = x;
    "_gameCont.dealerIndex": i32, |c| c.game.dealer_index, |c, x| c.game.dealer_index = x;
    "_gameCont.<BiggestRaiseThisTurn>k__BackingField": i32, |c| c.game.biggest_raise_this_turn(), |c, x| c.game.set_biggest_raise_this_turn(x);
    "_gameCont.<LastAction>k__BackingField": i32, |c| unsent(c, c.game.last_action()), |c, x| c.game.set_last_action(x);
    "_gameCont.<LastActionTarget>k__BackingField": u64, |c| unsent(c, c.game.last_action_target()), |c, x| c.game.set_last_action_target(x);
    "_gameCont.<LastActionValue>k__BackingField": i32, |c| unsent(c, c.game.last_action_value()), |c, x| c.game.set_last_action_value(x);
}

fn json(v: V) -> Value {
    match v {
        V::Bool(b) => b.into(),
        V::Int(n) => n.into(),
        V::Id(n) => n.into(),
        _ => Value::Null,
    }
}

macro_rules! seat_fields {
    ($($field:literal: $t:ty, |$p:ident| $read:expr, |$m:ident, $x:ident| $set:expr;)*) => {$(
        inventory::submit! {
            Field {
                path: concat!("_gameCont.<PlayerData>k__BackingField.*.", $field),
                read: |w, e| {
                    let seats = w.get::<CardTable>(e)?.game.base.player_data();
                    seats.iter().map(|$p| Some(json(Leaf::to_v(&$read, w)))).collect::<Option<_>>().map(V::Json)
                },
                set: Some(|w, e, v| {
                    let xs = array(v)?.iter().map(|x| <$t as Leaf>::from_json(x, w)).collect::<Result<Vec<_>, _>>()?;
                    let mut c = table(w, e)?;
                    let seats = c.game.base.player_data_mut();
                    if seats.len() != xs.len() {
                        return Err(format!("{} seats, vanilla has {}", seats.len(), xs.len()));
                    }
                    for ($m, $x) in seats.iter_mut().zip(xs) {
                        $set;
                    }
                    Ok(())
                }),
            }
        }
    )*};
}

seat_fields! {
    "<UserID>k__BackingField": u64, |p| p.user_id(), |p, x| p.user_id = x;
    "<State>k__BackingField": i32, |p| p.state() as i32, |p, x| p.state = seat_state(x)?;
    "<LeftRoundEarly>k__BackingField": bool, |p| p.left_round_early(), |p, x| p.left_round_early = x;
    "<SendCardDetails>k__BackingField": bool, |p| p.send_card_details(), |p, x| p.send_card_details = x;
    "availableInputs": i32, |p| p.available_inputs, |p, x| p.available_inputs = x;
    "betThisRound": i32, |p| p.bet_this_round, |p, x| p.bet_this_round = x;
    "betThisTurn": i32, |p| p.bet_this_turn, |p, x| p.bet_this_turn = x;
    "splitBetThisRound": i32, |p| p.blackjack.as_ref()?.split_bet_this_round, |p, x| p.blackjack.as_mut().ok_or(NO_MACHINE)?.split_bet_this_round = x;
    "insuranceBetThisRound": i32, |p| p.blackjack.as_ref()?.insurance_bet_this_round, |p, x| p.blackjack.as_mut().ok_or(NO_MACHINE)?.insurance_bet_this_round = x;
    "playingSplitCards": bool, |p| p.blackjack.as_ref()?.playing_split_cards, |p, x| p.blackjack.as_mut().ok_or(NO_MACHINE)?.playing_split_cards = x;
}

const BLANK: PlayingCard = PlayingCard { suit: 0, rank: 0 };

fn suit(c: &mut PlayingCard) -> &mut i32 {
    &mut c.suit
}

fn rank(c: &mut PlayingCard) -> &mut i32 {
    &mut c.rank
}

fn part(cards: &[Option<PlayingCard>], f: fn(&mut PlayingCard) -> &mut i32) -> Value {
    cards.iter().map(|c| Value::from(*f(&mut c.unwrap_or(BLANK)))).collect()
}

/// The cards with one part from `v`: suits and ranks arrive as two lists.
fn with_part(cards: &Cards, v: &Value, f: fn(&mut PlayingCard) -> &mut i32) -> Result<Cards, String> {
    array(v)?
        .iter()
        .enumerate()
        .map(|(i, x)| {
            let mut card = cards.get(i).copied().flatten().unwrap_or(BLANK);
            *f(&mut card) = x.as_i64().and_then(|x| i32::try_from(x).ok()).ok_or("not a card's part")?;
            Ok(Some(card))
        })
        .collect()
}

macro_rules! card_fields {
    ($($name:literal => $f:ident;)*) => {$(
        inventory::submit! {
            Field {
                path: concat!("_gameCont.communityCards.*.", $name),
                read: |w, e| {
                    let cards: Cards = w.get::<CardTable>(e)?.game.community_cards.iter().copied().map(Some).collect();
                    Some(V::Json(part(&cards, $f)))
                },
                set: Some(|w, e, v| {
                    let mut c = table(w, e)?;
                    let cards: Cards = c.game.community_cards.iter().copied().map(Some).collect();
                    c.game.community_cards = with_part(&cards, v, $f)?.into_iter().flatten().collect();
                    Ok(())
                }),
            }
        }
        inventory::submit! {
            Field {
                path: concat!("_gameCont.dealerCards.*.", $name),
                read: |w, e| Some(V::Json(part(&w.get::<CardTable>(e)?.blackjack.as_ref()?.dealer_cards, $f))),
                set: Some(|w, e, v| {
                    let mut c = table(w, e)?;
                    let b = c.blackjack.as_mut().ok_or(NO_MACHINE)?;
                    b.dealer_cards = with_part(&b.dealer_cards, v, $f)?;
                    Ok(())
                }),
            }
        }
        seat_cards! { concat!("_gameCont.<PlayerData>k__BackingField.*.Cards.*.", $name), $f, |p| Some(&p.cards), |m| Some(&mut m.cards) }
        seat_cards! { concat!("_gameCont.<PlayerData>k__BackingField.*.SplitCards.*.", $name), $f,
            |p| p.blackjack.as_ref().map(|b| &b.split_cards), |m| m.blackjack.as_mut().map(|b| &mut b.split_cards) }
    )*};
}

const NO_MACHINE: &str = "no blackjack machine";

macro_rules! seat_cards {
    ($path:expr, $f:ident, |$p:ident| $read:expr, |$m:ident| $set:expr) => {
        inventory::submit! {
            Field {
                path: $path,
                read: |w, e| {
                    let seats = w.get::<CardTable>(e)?.game.base.player_data();
                    seats.iter().map(|$p| $read.map(|c: &Cards| part(c, $f))).collect::<Option<_>>().map(V::Json)
                },
                set: Some(|w, e, v| {
                    let mut c = table(w, e)?;
                    let seats: &mut [CardPlayerData] = c.game.base.player_data_mut();
                    for ($m, v) in seats.iter_mut().zip(array(v)?) {
                        let cards: &mut Cards = $set.ok_or(NO_MACHINE)?;
                        *cards = with_part(cards, v, $f)?;
                    }
                    Ok(())
                }),
            }
        }
    };
}

card_fields! {
    "Suit" => suit;
    "Rank" => rank;
}
