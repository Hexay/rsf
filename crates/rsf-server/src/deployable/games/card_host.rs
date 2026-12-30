//! A card table's live game: [`CardTable`] holds what vanilla keeps in memory only, [`Table`] is that state taken out of
//! the world while the rules (`card_round_port`) run. Seats, pot and seat storages are the table's children.

use std::sync::atomic::{AtomicBool, Ordering};

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{CardGame, Entity as ProtoEntity};

use super::card_blackjack_port::{Blackjack, NUM_DECKS};
use super::card_controller_port::CardControllerEnv;
use super::card_data_port::{CardPlayerData, CardTableEnv};
use super::card_deck_port::StackOfCards;
use super::card_texas_port::TexasHoldEm;
use super::{Timer, timer};
use crate::deployable::ctx;
use super::card_chips::{move_scrap, scrap_id, scrap_in, shuffled};
use crate::entity::save::SaveInfo;
use crate::loot::LootInventory;
use crate::vehicle::mount::Mounted;

pub const CLASS: &str = "BaseCardGameEntity";
pub const STORAGE: &str = "CardGamePlayerStorage";

/// `_gameCont`, `storageLinked` and the linked children. Never saved.
#[derive(Component, Debug, Default)]
pub struct CardTable {
    pub game: TexasHoldEm,
    /// Set: a `BlackjackController`, whose base and last action are `game`'s.
    pub blackjack: Option<Blackjack>,
    pub deck: StackOfCards,
    pub(super) seats: Vec<Entity>,
    pub(super) storages: Vec<Entity>,
    pot: Option<Entity>,
    pub(super) storage_linked: bool,
    /// The state is out in a [`Table`]: `PlayerStorageChanged` finds a game in progress then.
    busy: bool,
    /// A `Save` sent the last action: the next update no longer carries it.
    pub(super) action_sent: AtomicBool,
}

struct Env {
    storages: Vec<Option<i32>>,
    pot: Option<i32>,
    seats: usize,
    now: f32,
}

impl CardTableEnv for Env {
    fn storage_scrap(&self, mount_index: i32, _: i32) -> Option<i32> {
        usize::try_from(mount_index).ok().and_then(|i| self.storages.get(i).copied().flatten())
    }
    fn unscaled_time(&self) -> f32 {
        self.now
    }
    fn cancel_turn_timer(&mut self, _: i32) {}
}

impl CardControllerEnv for Env {
    fn pot_scrap(&self, _: i32) -> Option<i32> {
        self.pot
    }
    fn mount_point_count(&self) -> usize {
        self.seats
    }
}

fn env_of(world: &World, c: &CardTable) -> Env {
    Env {
        storages: c.storages.iter().map(|&s| scrap_in(world, s)).collect(),
        pot: c.pot.and_then(|p| scrap_in(world, p)),
        seats: c.seats.len(),
        now: crate::sim::unscaled_time(world),
    }
}

/// The table's children as they stand: spawned one by one after it, or restored with it.
pub fn link(world: &mut World, table: Entity) {
    if world.get::<CardTable>(table).is_none_or(|c| c.busy) {
        return;
    }
    let seats = crate::vehicle::seats_of(world, table);
    let (storages, rest): (Vec<Entity>, Vec<Entity>) =
        crate::children::parented_children(world, table).into_iter().filter(|&c| ctx::is(world, c, "StorageContainer")).partition(|&c| ctx::is(world, c, STORAGE));
    let scrap = scrap_id(world);
    let loading = world.contains_resource::<crate::stability::LoadingSave>();
    let Some(mut c) = world.get_mut::<CardTable>(table) else { return };
    if c.game.base.player_data().len() != seats.len() {
        c.game.base.scrap_item_id = scrap;
        let blackjack = c.blackjack.is_some();
        let seat = |i| if blackjack { CardPlayerData::new_blackjack(scrap, i) } else { CardPlayerData::new(scrap, i, true) };
        c.game.base.set_player_data((0..seats.len() as i32).map(seat).collect());
    }
    c.storage_linked |= !loading && !storages.is_empty();
    (c.seats, c.storages, c.pot) = (seats, storages, rest.first().copied());
}

/// A table's `InitShared`, spawned or loaded; its children link themselves to it.
pub fn server_init(world: &mut World, e: Entity) {
    if ctx::is(world, e, CLASS) {
        let blackjack = ctx::is(world, e, "BlackjackMachine").then(Blackjack::default);
        let deck = shuffled(world, if blackjack.is_some() { NUM_DECKS } else { 1 });
        world.entity_mut(e).insert(CardTable { deck, blackjack, ..CardTable::default() });
        link(world, e);
    } else if let Some(t) = crate::children::parent_of(world, e).filter(|&t| world.get::<CardTable>(t).is_some()) {
        link(world, t);
    }
}

/// port: BaseCardGameEntity.Save — `potRef`, and the controller's part for clients only.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(c) = world.get::<CardTable>(e) else { return };
    let mut out = CardGame::default();
    // the loaded PotInstance.uid stands, whether or not its entity does
    let loaded = msg.card_game.as_ref().map_or(0, |g| g.pot_ref.0);
    out.pot_ref.0 = c.pot.map_or(loaded, |p| ctx::net_id(world, p));
    if !info.for_disk && c.storage_linked {
        c.game.clone().save(&env_of(world, c), &mut out);
        if let Some(b) = &c.blackjack {
            out.texas_hold_em = None;
            b.save(c.game.base.has_active_round(), c.game.base.player_data(), &mut out);
        }
        c.action_sent.store(true, Ordering::Relaxed);
    }
    msg.card_game = Some(Box::new(out));
}

/// port: BaseCardGameEntity.CanLootPlayerStorage — the player's own seat's storage, between rounds.
#[crate::probe::hit]
pub fn can_loot_player_storage(world: &World, player: Entity, storage: Entity) -> bool {
    // GetCardGameEntity: a storage without its table is a plain container
    let Some(c) = crate::children::parent_of(world, storage).and_then(|t| world.get::<CardTable>(t)) else { return true };
    let Some(seat) = world.get::<Mounted>(player).map(|m| m.seat) else { return false };
    let Some(i) = c.seats.iter().position(|&s| s == seat) else { return false };
    c.storages.get(i) == Some(&storage) && !c.game.base.player_data()[i].has_user_in_current_round()
}

/// The table's state out of the world, put back by [`Table::close`].
pub struct Table<'w> {
    pub world: &'w mut World,
    pub e: Entity,
    pub c: CardTable,
}

/// Runs `f` on `e`'s game; `None` when it is no table or its state is already out.
pub fn with<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut Table) -> R) -> Option<R> {
    link(world, e);
    let c = take_out(world, e)?;
    let mut t = Table { world, e, c };
    let r = f(&mut t);
    t.close();
    Some(r)
}

fn take_out(world: &mut World, e: Entity) -> Option<CardTable> {
    let mut c = world.get_mut::<CardTable>(e).filter(|c| !c.busy)?;
    Some(std::mem::replace(&mut *c, CardTable { busy: true, ..CardTable::default() }))
}

impl Table<'_> {
    fn close(&mut self) {
        if let Some(mut c) = self.world.get_mut::<CardTable>(self.e) {
            *c = std::mem::take(&mut self.c);
        }
    }

    /// `f` with the state back in the world: it may call into this table.
    pub fn outside(&mut self, f: impl FnOnce(&mut World)) {
        self.close();
        f(self.world);
        if let Some(c) = take_out(self.world, self.e) {
            self.c = c;
        }
    }

    pub fn env(&self) -> impl CardControllerEnv + use<> {
        env_of(self.world, &self.c)
    }

    pub fn scrap(&self, seat: usize) -> i32 {
        self.c.storages.get(seat).and_then(|&s| scrap_in(self.world, s)).unwrap_or(0)
    }

    pub fn pot(&self) -> i32 {
        self.c.pot.and_then(|p| scrap_in(self.world, p)).unwrap_or(0)
    }

    pub(super) fn storage(&self, seat: usize) -> Option<Entity> {
        self.c.storages.get(seat).copied()
    }

    pub(super) fn storages_then_pot(&self) -> Vec<Entity> {
        self.c.storages.iter().copied().chain(self.c.pot).collect()
    }

    pub fn update(&mut self) {
        if self.c.action_sent.swap(false, Ordering::Relaxed) {
            self.c.game.clear_last_action();
        }
        ctx::update(self.world, self.e);
    }

    pub fn set_last_action(&mut self, input: i32, target: u64, value: i32) {
        self.c.action_sent.store(false, Ordering::Relaxed);
        self.c.game.set_last_action(input);
        self.c.game.set_last_action_target(target);
        self.c.game.set_last_action_value(value);
    }

    pub fn invoke(&mut self, t: Timer, delay: f32) {
        ctx::invoke(self.world, self.e, timer(t), delay);
    }

    pub fn cancel(&mut self, t: Timer) {
        ctx::cancel(self.world, self.e, timer(t));
    }

    pub fn find_player(&self, userid: u64) -> Option<Entity> {
        if userid == 0 { None } else { crate::admin::find_by_id(self.world, userid) }
    }

    /// port: Facepunch.CardGames.CardGameController.TryMoveToPotStorage
    #[crate::probe::hit]
    pub fn to_pot(&mut self, seat: usize, max: i32) -> i32 {
        let (Some(&s), Some(p)) = (self.c.storages.get(seat), self.c.pot) else { return 0 };
        self.transfer(s, p, max)
    }

    /// port: Facepunch.CardGames.CardGameController.PayOutFromPot
    #[crate::probe::hit]
    pub fn pay_out(&mut self, seat: usize, max: i32) -> i32 {
        let (Some(&s), Some(p)) = (self.c.storages.get(seat), self.c.pot) else { return 0 };
        self.transfer(p, s, max)
    }

    /// port: Facepunch.CardGames.CardGameController.ClearPot
    #[crate::probe::hit]
    pub fn clear_pot(&mut self) {
        if let Some(mut inv) = self.c.pot.and_then(|p| self.world.get_mut::<LootInventory>(p)) {
            inv.0.items.clear();
            inv.0.dirty = true;
        }
    }

    fn transfer(&mut self, from: Entity, to: Entity, max: i32) -> i32 {
        move_scrap(self.world, from, to, max)
    }

    /// A fresh shuffled deck.
    pub fn new_deck(&mut self) {
        self.c.deck = shuffled(self.world, 1);
    }
}

/// port: BaseCardGameEntity.PostServerLoad — chips a round left in the pot go back in equal shares to the storages that
/// still hold some (none does: to all). A table whose pot or a storage didn't load dies, with what it stands on.
#[crate::probe::hit]
pub fn post_server_load(world: &mut World) {
    let tables: Vec<Entity> = world.query_filtered::<Entity, With<CardTable>>().iter(world).collect();
    for e in tables {
        link(world, e);
        let Some(mut c) = world.get_mut::<CardTable>(e) else { continue };
        c.storage_linked = true;
        let (storages, pot, seats) = (c.storages.clone(), c.pot, c.seats.len());
        let filled = |world: &World, s: Entity| world.get::<LootInventory>(s).is_some_and(|i| !i.0.items.is_empty());
        let full = storages.iter().filter(|&&s| filled(world, s)).count();
        if pot.is_none() || storages.len() < seats {
            let e = crate::children::parent_of(world, e).unwrap_or(e);
            crate::entity::invoke_lockstep::invoke(world, e, crate::entity::invoke::Invoke::KillMessage, 0.0);
        }
        let Some(pot) = pot else { continue };
        let shares = if full > 0 { full } else { seats };
        let amount = scrap_in(world, pot).unwrap_or(0);
        // CeilToInt of an integer division: rounded down
        let share = i32::try_from(shares).ok().filter(|&n| n > 0).map_or(0, |n| amount / n);
        for s in storages {
            if full == 0 || filled(world, s) {
                move_scrap(world, pot, s, share);
            }
        }
    }
}
