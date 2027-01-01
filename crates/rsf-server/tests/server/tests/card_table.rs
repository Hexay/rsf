//! A poker table: joining, blinds, turns and their timeout, leaving, the pot, and who sees which cards.

use std::collections::BTreeSet;

use bevy_ecs::prelude::*;
use rsf_net::Packet;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{CardGame, CardGameCardList};
use serde_json::{Value, json};

use super::car_lift_car::{id, spawn};
use super::damage_fixture::{Fight, player};
use super::harness::packets;
use super::held_tools::{SCRAP, call, content_with};
use crate::deployable::games::card_controller_port::CardGameState;
use crate::deployable::games::card_deck_port::{StackOfCards, get_card};
use crate::deployable::games::card_hand_port::eval5;
use crate::deployable::games::card_host::{CardTable, post_server_load, with};
use crate::deployable::ctx::Rpc;
use crate::entity::inventory::PlayerInventory;
use crate::entity::save::SaveInfo;
use crate::loot::LootInventory;
use crate::math::Vec3;

pub(super) const TABLE: u32 = 0x7711_0001;
const SEAT: u32 = 0x7711_0002;
const STORAGE: u32 = 0x7711_0003;
const POT: u32 = 0x7711_0004;
pub(super) const MACHINE: u32 = 0x7711_0005;
const CARDS: u32 = 0x7711_0101;
const RESULTS: u32 = 0x7711_0102;
pub(super) const PLAY: &str = "BaseCardGameEntity.RPC_Play";
pub(super) const INPUT: &str = "BaseCardGameEntity.RPC_PlayerInput";
pub(super) const LEAVE: &str = "BaseCardGameEntity.RPC_LeaveTable";
const OPEN: &str = "BaseCardGameEntity.RPC_OpenLoot";
const CALL: i32 = 2;
const CHECK: i32 = 8;

fn add_prefabs(entities: &mut Vec<Value>, components: &mut Vec<Value>) {
    // without a free dismount point standing up kills the player
    for (id, name) in [(TABLE, "cardtable"), (MACHINE, "blackjackmachine"), (SEAT, "cardseat")] {
        let bounds = json!({"center": {"x": 0.0, "y": 0.5, "z": 0.0}, "extents": {"x": 0.2, "y": 0.5, "z": 0.2}});
        components.push(json!({"prefabID": id, "path": format!("assets/test/{name}.prefab"), "bounds": bounds, "components": [
            {"$type": "MountPoints", "dismountPositions": [{"x": 2.0, "y": 0.0, "z": 0.0}]}]}));
    }
    let mut add = |id: u32, name: &str, chain: &[&str], fields: Value| {
        entities.push(json!({"prefabID": id, "path": format!("assets/test/{name}.prefab"), "type": chain[0], "flags": 0, "typeChain": chain, "fields": fields}));
    };
    let seat = json!({"isDriver": false, "prefab": "assets/test/cardseat.prefab"});
    add(TABLE, "cardtable", &["CardTable", "BaseCardGameEntity", "BaseVehicle", "BaseMountable", "BaseCombatEntity", "BaseEntity"],
        json!({"startHealth": 100.0, "mountPoints": [seat, seat]}));
    let driver = json!({"isDriver": true, "prefab": "assets/test/cardseat.prefab"});
    add(MACHINE, "blackjackmachine", &["BlackjackMachine", "BaseCardGameEntity", "BaseVehicle", "BaseMountable", "BaseCombatEntity", "BaseEntity"],
        json!({"startHealth": 100.0, "mountPoints": [seat, driver]}));
    add(SEAT, "cardseat", &["CardTableSeat", "BaseVehicleSeat", "BaseMountable", "BaseCombatEntity", "BaseEntity"], json!({"startHealth": 100.0, "maxMountDistance": 2.0}));
    let storage = json!({"startHealth": 100.0, "inventorySlots": 1, "isLootable": true, "dropsLoot": true, "allowedContents": "0",
        "allowedItem": "item:scrap", "onlyAcceptCategory": "All", "panelName": "cardtable"});
    add(STORAGE, "cardstorage", &["CardGamePlayerStorage", "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"], storage.clone());
    add(POT, "cardpot", &["StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"], storage);
}

pub(super) struct Poker {
    pub f: Fight,
    pub players: [Entity; 2],
    pub table: Entity,
    pub seats: [Entity; 2],
    pub storages: [Entity; 2],
    pub pot: Entity,
}

impl Poker {
    fn new(scrap: i32) -> Self {
        Self::at(TABLE, scrap)
    }

    /// Two seated players with `scrap` in each seat storage.
    pub fn at(prefab: u32, scrap: i32) -> Self {
        let mut content = content_with(add_prefabs);
        content.truth.pool.insert("ReceiveCardsForPlayer", CARDS);
        content.truth.pool.insert("OnResultsDeclared", RESULTS);
        let mut f = Fight::with(content);
        let players = [player(&f.h, 1), player(&f.h, 2)];
        let pos = f.a_pos;
        let w = f.h.sim.world_mut();
        let here = Vec3::new(pos.x, pos.y, pos.z + 1.0);
        let table = spawn(w, prefab, here, None);
        let seats = [(); 2].map(|()| spawn(w, SEAT, here, Some(table)));
        let pot = spawn(w, POT, here, Some(table));
        let storages = [(); 2].map(|()| spawn(w, STORAGE, here, Some(table)));
        crate::vehicle::spawned::link(w, table, &seats);
        for i in 0..2 {
            crate::vehicle::mount::mount_player(w, players[i], seats[i], pos);
        }
        let mut p = Self { f, players, table, seats, storages, pot };
        for s in storages {
            p.put(s, scrap);
        }
        p
    }

    fn playing(scrap: i32) -> Self {
        let mut p = Self::new(scrap);
        p.rpc(0, PLAY, &[]);
        p.rpc(1, PLAY, &[]);
        p
    }

    pub fn w(&mut self) -> &mut World {
        self.f.h.sim.world_mut()
    }

    fn put(&mut self, storage: Entity, n: i32) {
        let item = crate::item_create::create(self.w(), SCRAP, n).unwrap();
        self.w().get_mut::<LootInventory>(storage).unwrap().0.insert(item).unwrap();
    }

    /// Player 0 through the wire, player 1 through the same handler.
    pub fn rpc(&mut self, who: usize, key: &'static str, args: &[i32]) {
        let bytes: Vec<u8> = args.iter().flat_map(|v| v.to_le_bytes()).collect();
        let (table, player) = (self.table, self.players[who]);
        if who == 0 {
            let table = id(self.f.h.sim.world(), table);
            call(&mut self.f, table, key, bytes);
        } else {
            let run = crate::deployable::games::handler(key).unwrap();
            run(self.w(), &Rpc { player, target: table, key, args: &bytes }).unwrap();
        }
    }

    fn act(&mut self, input: i32) {
        let who = self.active();
        self.rpc(who, INPUT, &[input, 0]);
    }

    /// The scrap in the player's main inventory.
    pub fn carried(&self, who: usize) -> i32 {
        let inv = self.f.h.sim.world().get::<PlayerInventory>(self.players[who]).unwrap();
        inv.containers.0[crate::item::moves::MAIN].items.iter().filter(|i| i.itemid == SCRAP).map(|i| i.amount).sum()
    }

    pub fn stand_up(&mut self, who: usize) {
        let (player, seat, pos) = (self.players[who], self.seats[who], self.f.a_pos);
        crate::vehicle::dismount::dismount_player(self.w(), player, seat, Some(pos));
    }

    pub fn t(&self) -> &CardTable {
        self.f.h.sim.world().get(self.table).unwrap()
    }

    pub fn state(&self) -> CardGameState {
        self.t().game.base.state()
    }

    fn active(&self) -> usize {
        self.t().game.base.try_get_active_player().unwrap()
    }

    fn scrap(&self, e: Entity) -> i32 {
        self.f.h.sim.world().get::<LootInventory>(e).unwrap().0.items.iter().map(|i| i.amount).sum()
    }

    pub fn chips(&self) -> [i32; 3] {
        [self.scrap(self.storages[0]), self.scrap(self.storages[1]), self.scrap(self.pot)]
    }

    pub fn saved(&self, for_disk: bool) -> CardGame {
        let w = self.f.h.sim.world();
        let mut msg = Default::default();
        let info = SaveInfo { for_connection: crate::net::ConnId(1), time: 0.0, frame: 0, for_disk, real: None };
        crate::deployable::games::card_host::save(w, self.table, info, &mut msg);
        *msg.card_game.unwrap()
    }
}

#[test]
fn joining_and_leaving_alone_each_send_the_table() {
    let mut p = Poker::new(200);
    p.f.wait(0.5);
    for key in [PLAY, LEAVE, PLAY, LEAVE] {
        let table = id(p.f.h.sim.world(), p.table);
        let mut sent = call(&mut p.f, table, key, Vec::new());
        sent.extend(p.f.wait(0.3));
        let n = packets(&sent, 1).iter().filter(|m| matches!(m, Packet::Entities(e) if e.entity.base_networkable.as_ref().is_some_and(|b| b.uid.0 == table))).count();
        assert_eq!(n, 1, "{key}");
    }
    assert_eq!(p.state(), CardGameState::NotPlaying);
}

#[test]
fn two_players_start_a_round_with_the_blinds_in_the_pot() {
    let p = Poker::playing(200);
    assert_eq!(p.state(), CardGameState::InGameRound);
    let mut chips = p.chips();
    chips[..2].sort_unstable();
    assert_eq!(chips, [190, 195, 15]);
    let s = p.saved(false);
    assert_eq!((s.pot, s.players.len()), (15, 2));
}

#[test]
fn a_hand_goes_to_its_player_only() {
    let mut p = Poker::new(200);
    p.rpc(1, PLAY, &[]);
    let table = id(p.f.h.sim.world(), p.table);
    let sent = call(&mut p.f, table, PLAY, Vec::new());
    for (who, conn) in [(0, 1), (1, 2)] {
        let hands: Vec<Vec<i32>> = packets(&sent, conn).iter().filter_map(|m| match m {
            Packet::RpcMessage(r) if r.name_id == CARDS => Some(CardGameCardList::decode(&r.args, Default::default()).unwrap().cards),
            _ => None,
        }).collect();
        let own: Vec<i32> = p.t().game.base.player_data()[who].cards.iter().map(|c| c.map_or(-1, |c| c.suit * 13 + c.rank)).collect();
        assert_eq!((own.len(), hands), (2, vec![own]));
    }
    assert!(p.saved(false).players.iter().all(|s| s.cards == [-1, -1]));
    assert!(p.saved(true).players.is_empty(), "a round is not saved to disk");
}

#[test]
fn a_turn_left_for_30_seconds_folds_and_the_next_round_follows() {
    let mut p = Poker::playing(200);
    let other = 1 - p.active();
    p.f.wait(29.0);
    assert_eq!(p.state(), CardGameState::InGameRound);
    // a wait is one frame: the turn runs out in the first, the round ends in the next
    p.f.wait(2.0);
    assert_eq!(p.state(), CardGameState::InGameRoundEnding);
    p.f.wait(0.1);
    assert_eq!(p.state(), CardGameState::InGameBetweenRounds);
    let want = if other == 0 { [205, 195, 0] } else { [195, 205, 0] };
    assert_eq!(p.chips(), want);
    p.f.wait(8.5);
    assert_eq!(p.state(), CardGameState::InGameRound);
}

#[test]
fn checking_to_the_river_ends_in_a_showdown_that_pays_the_whole_pot() {
    let mut p = Poker::playing(200);
    p.act(CALL);
    p.act(CHECK);
    for cards in [3, 4, 5] {
        assert_eq!(p.t().game.community_cards.len(), cards);
        p.f.wait(1.2);
        p.act(CHECK);
        p.act(CHECK);
    }
    p.f.wait(0.3);
    assert_eq!(p.state(), CardGameState::InGameBetweenRounds);
    let [a, b, pot] = p.chips();
    assert_eq!((a + b, pot), (400, 0));
    let results = &p.t().game.base.result_info().results;
    assert_eq!(results.iter().map(|r| r.winnings).sum::<i32>(), 20);
    let winners: Vec<u64> = results.iter().map(|r| r.id).collect();
    for s in p.saved(false).players {
        assert_eq!(s.cards.iter().all(|&c| c >= 0), winners.contains(&s.userid), "only a winner's hand is shown");
    }
}

#[test]
fn standing_up_in_a_round_takes_the_own_chips_and_leaves_the_bet() {
    let mut p = Poker::playing(200);
    let who = p.active();
    let left = p.scrap(p.storages[who]);
    let before = p.carried(who);
    p.stand_up(who);
    p.f.wait(0.3);
    assert_eq!(p.carried(who) - before, left);
    assert_eq!(p.scrap(p.storages[1 - who]) + left, 400);
    assert_eq!(p.scrap(p.pot), 0);
}

#[test]
fn the_seat_storage_opens_only_outside_a_round() {
    let mut p = Poker::new(200);
    let looting = |p: &Poker| p.f.h.sim.world().get::<crate::loot::panel::Looting>(p.players[0]).is_some();
    p.rpc(0, PLAY, &[]);
    p.rpc(1, PLAY, &[]);
    p.rpc(0, OPEN, &[]);
    assert!(!looting(&p));
    p.rpc(0, LEAVE, &[]);
    p.rpc(0, OPEN, &[]);
    assert!(looting(&p));
}

#[test]
fn a_loaded_table_shares_the_pot_among_the_storages_with_chips() {
    let mut p = Poker::new(100);
    let (pot, empty) = (p.pot, p.storages[1]);
    p.put(pot, 31);
    p.w().get_mut::<LootInventory>(empty).unwrap().0.items.clear();
    post_server_load(p.w());
    assert_eq!(p.chips(), [131, 0, 0]);

    let mut p = Poker::new(100);
    let pot = p.pot;
    p.put(pot, 31);
    post_server_load(p.w());
    assert_eq!(p.chips(), [115, 115, 1]);
    assert_eq!(p.state(), CardGameState::NotPlaying);
}

fn deck(p: &mut Poker) -> Vec<i32> {
    let table = p.table;
    with(p.w(), table, |t| {
        t.new_deck();
        t.c.deck.cards.iter().map(|c| c.suit * 13 + c.rank).collect()
    }).unwrap()
}

/// `RandomNumberGenerator.GetInt32` leaves no state to replay: the recording holds its results.
#[test]
fn a_recorded_shuffle_gives_the_recorded_deck_once() {
    let zeros = json!({"t": 1.0, "tt": f32::to_bits(1.0e6), "rts": vec![0; 51]});
    let of_the_save = json!({"t": 0.0, "tt": f32::to_bits(-1.0), "rts": vec![1; 51]});
    let mut p = Poker::new(0);
    p.f.h.advance(std::time::Duration::from_secs(1));
    p.w().insert_resource(crate::persist::clocks::LoadedAt { time: 0.0, ..Default::default() });
    p.w().insert_resource(super::pins::load(&json!({"clock_ticks": {"shuffle": {"52": [of_the_save, zeros]}}}).to_string()));
    // every draw 0: the top card changes places with the bottom one, then the next, …
    let want: Vec<i32> = (1..52).chain([0]).collect();
    assert_eq!(deck(&mut p), want);
    assert_ne!(deck(&mut p), want);
}

/// A live server never shuffles from a stream (its seed is public); a replay always does.
#[test]
fn a_live_deck_is_not_drawn_from_a_stream() {
    const SITE: &str = "StackOfCards.ShuffleDeck";
    let next = |p: &mut Poker| p.w().resource::<crate::rand::SimStreams>().peek(SITE).range_int(0, i32::MAX);
    let mut live = Poker::new(0);
    let before = next(&mut live);
    let (a, b) = (deck(&mut live), deck(&mut live));
    assert_ne!(a, b);
    assert_eq!(next(&mut live), before);
    assert_eq!(a.iter().collect::<BTreeSet<_>>().len(), 52);
    let replayed = [(); 2].map(|()| {
        let mut p = Poker::new(0);
        p.w().resource_mut::<crate::ServerConfig>().determ.seed = Some(1);
        deck(&mut p)
    });
    assert_eq!(replayed[0], replayed[1]);
}

/// Vanilla's shuffle takes nothing from `Random.state`: in lockstep every draw after it would part.
#[test]
fn a_shuffle_leaves_the_lockstep_stream_alone() {
    use crate::rand::shared::{Shared, take};
    let mut p = Poker::new(0);
    p.w().resource_mut::<crate::ServerConfig>().determ.seed = Some(1);
    p.w().insert_resource(Shared::new(1, 0, Vec::new()));
    let before = take(p.w(), "any").unwrap().s;
    assert_eq!(deck(&mut p).iter().collect::<BTreeSet<_>>().len(), 52);
    assert_eq!(take(p.w(), "any").unwrap().s, before);
}

#[test]
fn every_kind_of_hand_has_its_own_score() {
    let mut seen = BTreeSet::new();
    for hand in 0..13i32.pow(5) {
        let r = [0, 1, 2, 3, 4].map(|k| hand / 13i32.pow(k) % 13);
        if r.windows(2).any(|w| w[0] < w[1]) || r[0] == r[4] {
            continue;
        }
        seen.insert(eval5([0, 1, 2, 3, 4].map(|k| get_card(k as i32 % 4, r[k]))));
        if r.windows(2).all(|w| w[0] > w[1]) {
            seen.insert(eval5(r.map(|r| get_card(0, r))));
        }
    }
    assert!(seen.iter().copied().eq(1..=7462));
    let of = |r: [i32; 5]| eval5([0, 1, 2, 3, 0].into_iter().zip(r).map(|(s, r)| get_card(s, r)).collect::<Vec<_>>().try_into().unwrap());
    // the class limits of PokerLib.EvalToResultName
    assert_eq!([of([12, 12, 12, 12, 11]), of([0, 0, 0, 0, 1])], [11, 166]);
    assert_eq!([of([12, 12, 12, 11, 11]), of([0, 0, 0, 1, 1])], [167, 322]);
    assert_eq!([of([12, 11, 10, 9, 8]), of([12, 3, 2, 1, 0])], [1600, 1609]);
    assert_eq!([of([12, 12, 12, 11, 10]), of([0, 0, 0, 2, 1])], [1610, 2467]);
    assert_eq!([of([12, 12, 11, 11, 10]), of([1, 1, 0, 0, 2])], [2468, 3325]);
    assert_eq!([of([12, 12, 11, 10, 9]), of([0, 0, 3, 2, 1])], [3326, 6185]);
    assert_eq!([of([12, 11, 10, 9, 7]), of([5, 3, 2, 1, 0])], [6186, 7462]);
    assert_eq!(StackOfCards::new(1, &mut |_| 0).cards.len(), 52);
}
