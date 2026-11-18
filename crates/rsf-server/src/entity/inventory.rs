//! `PlayerInventory` on the player entity: container setup, the default loadout with its held
//! entities, the active item, and `UpdatedItemContainer` network updates.

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::{PlayerInventory as ProtoInventory, UpdateItemContainer};

use super::groups::Groups;
use super::held::{self, Held};
use super::player::Player;
use super::{NetIds, NetIndex, NetworkDirty, Networkable, rpc};
use crate::item::container::Accept;
use crate::item::container_flags::{BELT, CLOTHING, IS_PLAYER};
use crate::item::moves::{self, Containers};
use crate::item::save::{save_container, save_container_with};
use crate::item::{Item, ItemContainer, OWNERSHIP_BORN};
use crate::net::Outbox;
use crate::sim::SimTime;
use crate::truth::ItemDefinitions;

pub const UPDATED_ITEM_CONTAINER: u32 = 1_571_447_769;
/// `InvokeRepeating(InventoryUpdate, 1f, 0.1f * Random.Range(0.99f, 1.01f))`: the repeat is
/// drawn per wake (`player::end_sleeping_invokes`); a replay takes the one fitted to vanilla's runs
/// and follows the recorded runs (`pinned_tick`). `ServerUpdate` always gets 0.1.
const INVENTORY_UPDATE_DELAY: f32 = 1.0;
pub(crate) const INVENTORY_UPDATE_PERIOD: f32 = 0.1;

#[derive(Component, Debug, Clone)]
pub struct PlayerInventory {
    pub containers: Containers,
    /// `svActiveItemID`, 0 for none.
    pub active_item: u64,
    /// The next `InventoryUpdate` invoke, sim seconds; `None` while asleep.
    pub next_update: Option<f32>,
    /// The invoke's repeat for this wake.
    pub update_period: f32,
}

impl PlayerInventory {
    /// port: PlayerInventory.Initialize + ServerInit — main 24, belt 6, wear 8 (volume 2), uids
    /// taken in that order right after the player's own id.
    #[crate::probe::hit]
    pub fn server_init(ids: &mut NetIds) -> Self {
        let mut c = |cap, flags, volume, accept| {
            ItemContainer::server_initialize(ids.take().0, cap, flags, volume, accept)
        };
        let main = c(24, IS_PLAYER, 0, Accept::Any);
        let belt = c(6, IS_PLAYER | BELT, 0, Accept::Belt);
        let wear = c(8, IS_PLAYER | CLOTHING, 2, Accept::Wear);
        Self {
            containers: Containers([main, belt, wear]),
            active_item: 0,
            next_update: None,
            update_period: INVENTORY_UPDATE_PERIOD,
        }
    }

    /// port: BasePlayer.GetActiveItem — the active uid looked up in the belt only.
    #[crate::probe::hit]
    pub fn active(&self) -> Option<&Item> {
        let belt = &self.containers.0[moves::BELT];
        belt.find(self.active_item).map(|i| &belt.items[i])
    }

    /// port: PlayerInventory.Save — main only for the owner (or disk); wear and belt always, wear
    /// with its items' contents only for disk.
    #[crate::probe::hit]
    pub fn save(&self, owner: bool, for_disk: bool) -> ProtoInventory {
        let [main, belt, wear] = &self.containers.0;
        ProtoInventory {
            inv_main: owner.then(|| Box::new(save_container(main))),
            inv_belt: Some(Box::new(save_container(belt))),
            inv_wear: Some(Box::new(save_container_with(wear, for_disk))),
        }
    }
}

/// port: PlayerInventory.GiveDefaultItems — `Strip`, then rock and torch into the belt, each
/// created with its held entity and `SetItemOwnership(player, BornPhrase)`; no game-mode
/// loadouts, client skins (`client.rockskin`), birthday cake or XMas snowballs.
#[crate::probe::hit]
pub fn give_default_items(world: &mut World, player: Entity) {
    let held: Vec<Entity> = world
        .get::<Networkable>(player)
        .map(|n| n.id)
        .map(|id| held::children_of(world, id))
        .unwrap_or_default();
    for e in held {
        super::kill::kill(world, e);
    }
    if world.get::<Player>(player).is_none() {
        return;
    }
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(player) {
        for c in &mut inv.containers.0 {
            if !c.items.is_empty() {
                c.items.clear();
                c.dirty = true;
            }
        }
        inv.active_item = 0;
    }
    for short in ["rock", "torch"] {
        let Some(item) = create_item(world, short) else {
            tracing::error!("GiveDefaultItems: no item definition {short}");
            continue;
        };
        let mut item = item;
        crate::item_create::set_ownership_by(world, &mut item, player, OWNERSHIP_BORN);
        let held = item.held_entity;
        let given = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
            world
                .get_mut::<PlayerInventory>(player)
                .is_some_and(|mut inv| inv.containers.give(&defs, item, Some(moves::BELT)).is_ok())
        });
        if given && held != 0 {
            held::set_owner_player(world, super::NetId(held), player);
        }
    }
}

/// port: ItemManager.CreateByName (`item_create::create`; a `playerOnlyEntity` gets its held
/// entity when a player receives it, `held::on_given_to_player`).
#[crate::probe::hit]
pub fn create_item(world: &mut World, shortname: &str) -> Option<Item> {
    let itemid = world.resource::<ItemDefinitions>().by_name(shortname)?.itemid;
    crate::item_create::create(world, itemid, 1)
}

/// port: BasePlayer.UpdateActiveItem — the old item's held entity holstered, the new one held,
/// `SendNetworkUpdate` (`antihack.hotbar_network_mode` 0), then `UpdatedVisibleHolsteredItems`.
/// The id is kept even when the belt has no such item (vanilla does: GetActiveItem then returns
/// null).
#[crate::probe::hit]
pub fn update_active_item(world: &mut World, player: Entity, item_uid: u64) {
    let Some(inv) = world.get::<PlayerInventory>(player) else {
        return;
    };
    if inv.active_item == item_uid {
        return;
    }
    let old_uid = inv.active().map_or(0, |i| i.uid);
    let old = inv.active().map(|i| i.held_entity);
    tracing::debug!("{player:?}: active item {} -> {item_uid}", inv.active_item);
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(player) {
        inv.active_item = item_uid;
    }
    if let Some(e) = old.and_then(|id| held_entity(world, id)) {
        held::set_held(world, e, false);
    }
    world.entity_mut(player).insert(NetworkDirty);
    let new = world
        .get::<PlayerInventory>(player)
        .and_then(|inv| inv.active().map(|i| i.held_entity));
    if let Some(e) = new.and_then(|id| held_entity(world, id)) {
        held::set_held(world, e, true);
    }
    super::holster::updated_visible_holstered_items(world, player);
    let new_uid = world.get::<PlayerInventory>(player).and_then(|inv| inv.active().map(|i| i.uid)).unwrap_or(0);
    crate::plugins::world_hooks::active_item_changed(world, player, old_uid, new_uid);
}

fn held_entity(world: &World, id: u64) -> Option<Entity> {
    let e = *world.resource::<NetIndex>().0.get(&super::NetId(id))?;
    (world.get::<Held>(e).is_some() && held::is_held_entity(world, e)).then_some(e)
}

/// port: BasePlayer.EndSleeping's `InvokeRepeating(InventoryUpdate, 1f, repeat)` — `repeat` is
/// its draw; a replay's fitted one for this wake replaces it. Gotcha: a replay without a fit runs
/// 0.1, the draw's middle (ours' draw is not vanilla's).
#[crate::probe::hit]
pub fn start_inventory_updates(world: &mut World, player: Entity, repeat: f32) {
    let now = world.resource::<SimTime>().seconds();
    let user = world.get::<Player>(player).map_or(0, |p| p.userid);
    let pins = world.get_resource::<crate::gather::pins::SpawnPins>();
    // A wake while the pins' clock is held (players in game when the window opens) is at its start.
    let at = crate::populate::pinned::clock(world).unwrap_or(0.0);
    let fitted = pins.and_then(|pins| pins.inventory.period_of(user, at));
    let repeat = fitted.unwrap_or(if pins.is_some() { INVENTORY_UPDATE_PERIOD } else { repeat });
    let first = pinned_tick(world, player, now, now + INVENTORY_UPDATE_DELAY);
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(player) {
        inv.next_update = Some(first);
        inv.update_period = repeat;
    }
}

/// port: BasePlayer.InventoryUpdate (the invoke, every frame: Inbound) → PlayerInventory.ServerUpdate(0.1).
#[crate::probe::hit]
pub fn inventory_update(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    for e in super::network::subscribers_in_order(world) {
        let due = world
            .get::<PlayerInventory>(e)
            .and_then(|i| i.next_update)
            .is_some_and(|t| t <= now);
        let alive = world
            .get::<Player>(e)
            .is_some_and(|p| p.lifestate == super::player::life::ALIVE);
        if !due {
            continue;
        }
        // InvokeHandlerBase.DoTick: the next run stays on the invoke's grid.
        let next = world
            .get::<PlayerInventory>(e)
            .and_then(|i| Some((i.next_update?, i.update_period)))
            .map(|(t, repeat)| pinned_tick(world, e, now, super::invoke_handler::reschedule(now, t, repeat)));
        if let Some(mut inv) = world.get_mut::<PlayerInventory>(e) {
            inv.next_update = next;
        }
        if alive {
            let temperature = crate::metabolism::environment::late_temperature(world, e);
            server_update_by(world, e, INVENTORY_UPDATE_PERIOD, temperature);
        }
    }
}

/// The run after `now` when the capture recorded vanilla's (ClockTap `inventory`, `tt`); else the
/// observed run nearest `next` (within half a period: `inventory_ticks`, its period is drawn per
/// wake and hitches shift it); else `next`.
fn pinned_tick(world: &World, player: Entity, now: f32, next: f32) -> f32 {
    let Some(pins) = world.get_resource::<crate::gather::pins::SpawnPins>() else {
        return next;
    };
    let user = world.get::<Player>(player).map_or(0, |p| p.userid);
    if let Some(run) = pins.clocks.inventory_run_after(user, now) {
        return run;
    }
    let ticks = pins.inventory.ticks_of(user);
    crate::populate::pinned::nearest_tick(world, ticks, next, INVENTORY_UPDATE_PERIOD / 2.0).unwrap_or(next)
}

/// port: PlayerInventory.ServerUpdate(0f): containers take the temperature, nothing cooks.
#[crate::probe::hit]
pub fn server_update(world: &mut World, player: Entity) {
    let temperature = crate::metabolism::environment::current_temperature(world, player);
    server_update_by(world, player, 0.0, temperature);
}

/// port: PlayerInventory.ServerUpdate → UpdateContainer → SendUpdatedInventory — each dirty
/// container as RPC UpdatedItemContainer: main to the owner, belt to the group, wear to the
/// owner and (without its items' contents) to everyone else in the group. The crafting queue
/// runs first (`craft::inventory_tick`), then the containers' temperature and cooking
/// (`inventory_cook`) at the player's `currentTemperature`.
#[crate::probe::hit]
fn server_update_by(world: &mut World, player: Entity, delta: f32, temperature: f32) {
    crate::craft::inventory_tick(world, player);
    super::inventory_cook::update(world, player, delta, temperature);
    let (Some(owner), Some(net)) = (
        world.get::<Player>(player).and_then(|p| p.owner),
        world.get::<Networkable>(player).cloned(),
    ) else {
        return;
    };
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else {
        return;
    };
    let mut sends = Vec::new();
    for (ty, c) in inv.containers.0.iter_mut().enumerate() {
        if c.dirty {
            c.dirty = false;
            let msg = |include| UpdateItemContainer {
                r#type: ty as i32,
                container: vec![save_container_with(c, include)],
            };
            let own = msg(true).to_bytes().unwrap_or_default();
            let others = if ty == moves::WEAR { msg(false).to_bytes().unwrap_or_default() } else { own.clone() };
            sends.push((ty, own, others));
        }
    }
    let subs = net
        .group
        .map(|g| world.resource::<Groups>().subscribers(g).to_vec())
        .unwrap_or_default();
    let mut out = world.resource_mut::<Outbox>();
    for (ty, own, others) in sends {
        let to: Vec<_> = match ty {
            moves::MAIN => vec![owner],
            moves::BELT => subs.clone(),
            _ => std::iter::once(owner)
                .chain(subs.iter().copied().filter(|&c| c != owner))
                .collect(),
        };
        for c in to {
            let args = if c == owner { own.clone() } else { others.clone() };
            rpc::client_rpc(&mut out, c, net.id, UPDATED_ITEM_CONTAINER, args);
        }
    }
}
