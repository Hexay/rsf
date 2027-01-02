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
use crate::truth::ItemDefinitions;

pub const UPDATED_ITEM_CONTAINER: u32 = 1_571_447_769;
/// `InvokeRepeating(InventoryUpdate, 1f, 0.1f * Random.Range(0.99f, 1.01f))`: the repeat is
/// drawn per wake (`player::end_sleeping_invokes`); a replay takes the one fitted to vanilla's runs
/// and follows the recorded runs (`inventory_tick`). `ServerUpdate` always gets 0.1.
pub(crate) const INVENTORY_UPDATE_PERIOD: f32 = 0.1;

#[derive(Component, Debug, Clone)]
pub struct PlayerInventory {
    pub containers: Containers,
    /// `svActiveItemID`, 0 for none.
    pub active_item: u64,
    /// The next `InventoryUpdate` invoke, sim seconds; `None` while asleep.
    pub next_update: Option<f32>,
    /// That run's recorded `Time.time` (ClockTap `inventory`), when pinned to one.
    pub next_run: Option<f32>,
    /// That run's frame (`Time.time`) when only its send was recorded: the hour it reads, not when it is due.
    pub sent_frame: Option<f32>,
    /// The invoke's repeat for this wake.
    pub update_period: f32,
}

impl PlayerInventory {
    /// port: PlayerInventory.Initialize — main 24, belt 6, wear 8 (volume 2), uids
    /// taken in that order right after the player's own id.
    /// port: PlayerInventory.ServerInit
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
            next_run: None,
            sent_frame: None,
            update_period: INVENTORY_UPDATE_PERIOD,
        }
    }

    /// port: BasePlayer.GetActiveItem — the active uid looked up in the belt only.
    #[crate::probe::hit]
    pub fn active(&self) -> Option<&Item> {
        let belt = &self.containers.0[moves::BELT];
        belt.find(self.active_item).map(|i| &belt.items[i])
    }

    /// port: PlayerInventory.Save — `for_disk`: also to the player's own connection (BasePlayer.Save). Belt and wear
    /// always, main and what is inside worn items only then.
    #[crate::probe::hit]
    pub fn save(&self, for_disk: bool) -> ProtoInventory {
        let [main, belt, wear] = &self.containers.0;
        ProtoInventory {
            inv_main: for_disk.then(|| Box::new(save_container(main))),
            inv_belt: Some(Box::new(save_container(belt))),
            inv_wear: Some(Box::new(save_container_with(wear, for_disk))),
        }
    }
}

/// port: PlayerInventory.GiveDefaultItems — `Strip`, then rock and torch into the belt, then
/// on a birthday (vanilla's date, `player_inv_find::vanilla_today`) a cake to the belt and a
/// party hat to the wear container, and with `XMas.enabled` three snowballs to the belt; each
/// via [`try_give_item`]. No game-mode loadouts or client skins (`client.rockskin`).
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
        try_give_item(world, player, short, moves::BELT);
    }
    let today = super::player_inv_find::vanilla_today(world);
    if super::player_inv_find::is_birthday(world, today) && !super::player_flags::is_in_tutorial(world, player) {
        try_give_item(world, player, "cakefiveyear", moves::BELT);
        try_give_item(world, player, "partyhat", moves::WEAR);
    }
    if super::player_inv_find::is_christmas(world) && !super::player_flags::is_in_tutorial(world, player) {
        for _ in 0..3 {
            try_give_item(world, player, "snowball", moves::BELT);
        }
    }
}

/// GiveDefaultItems' local `TryGiveItem`: created with its held entity, `SetItemOwnership(player,
/// BornPhrase)`, given to `container`.
fn try_give_item(world: &mut World, player: Entity, short: &str, container: usize) {
    let Some(mut item) = create_item(world, short) else {
        tracing::error!("GiveDefaultItems: no item definition {short}");
        return;
    };
    crate::item_create::set_ownership_by(world, &mut item, player, OWNERSHIP_BORN);
    let (held, itemid) = (item.held_entity, item.itemid);
    let given = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        world
            .get_mut::<PlayerInventory>(player)
            .is_some_and(|mut inv| inv.containers.give(&defs, item, Some(container)).is_ok())
    });
    if given && world.get::<super::holster::Holdables>(player).is_none() {
        super::holster::on_added_removed_before_watch(world, player, itemid);
    }
    if given && held != 0 {
        held::set_owner_player(world, super::NetId(held), player);
    }
    if given && container == moves::WEAR {
        super::player_inv_events::on_clothing_changed(world, player);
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
/// null), but 0 for a weapon drawn in a safe zone.
#[crate::probe::hit]
pub fn update_active_item(world: &mut World, player: Entity, item_uid: u64) {
    let Some(inv) = world.get::<PlayerInventory>(player) else {
        return;
    };
    if inv.active_item == item_uid {
        return;
    }
    let belt = &inv.containers.0[moves::BELT];
    let itemid = belt.find(item_uid).map(|i| belt.items[i].itemid);
    let item_uid = if super::player_misc::is_item_hold_restricted(world, player, itemid) { 0 } else { item_uid };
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
    if new.is_some() {
        super::player_stall::notify_gestures_new_item_equipped(world, player);
    }
    super::holster::updated_visible_holstered_items(world, player);
    let new_uid = world.get::<PlayerInventory>(player).and_then(|inv| inv.active().map(|i| i.uid)).unwrap_or(0);
    crate::plugins::world_hooks::active_item_changed(world, player, old_uid, new_uid);
}

fn held_entity(world: &World, id: u64) -> Option<Entity> {
    let e = *world.resource::<NetIndex>().0.get(&super::NetId(id))?;
    (world.get::<Held>(e).is_some() && held::is_held_entity(world, e)).then_some(e)
}

pub use super::inventory_tick::{run_due_updates, start_inventory_updates};

/// port: PlayerInventory.ServerUpdate(float) — a delta of 0: containers take the temperature, nothing cooks.
#[crate::probe::hit]
pub fn server_update(world: &mut World, player: Entity) {
    let temperature = crate::metabolism::environment::late_temperature(world, player);
    server_update_by(world, player, 0.0, temperature);
}

/// port: PlayerInventory.ServerUpdate → UpdateContainer → SendUpdatedInventory — each dirty
/// container as RPC UpdatedItemContainer: main to the owner, belt to the group, wear to the
/// owner and (without its items' contents) to everyone else in the group. The crafting queue
/// runs first (`craft::inventory_tick`), then the containers' temperature and cooking
/// (`inventory_cook`) at the player's `currentTemperature`.
#[crate::probe::hit]
pub(super) fn server_update_by(world: &mut World, player: Entity, delta: f32, temperature: f32) {
    crate::craft::inventory_tick(world, player);
    super::inventory_cook::update(world, player, delta, temperature);
    send_containers(world, player, false);
}

/// `SendSnapshot`'s sends (`persist::sleeper::send_inventory_snapshot`): every container as it stands, no
/// temperature written.
pub fn send_snapshot(world: &mut World, player: Entity) {
    send_containers(world, player, true);
}

/// `SendUpdatedInventory` of the dirty containers (then `InvalidateNetworkCache`), or of all three for a
/// snapshot; either clears `dirty` (a loaded container is dirty until its first send).
fn send_containers(world: &mut World, player: Entity, snapshot: bool) {
    let owner = world.get::<Player>(player).and_then(|p| p.owner);
    let Some(net) = world.get::<Networkable>(player).cloned() else { return };
    super::contents_dirty::apply(world, player);
    let Some(mut inv) = world.get_mut::<PlayerInventory>(player) else {
        return;
    };
    // (type,NetworkInventoryMode, UpdateItemContainer) per SendUpdatedInventoryInternal call.
    let mut sends = Vec::new();
    for (ty, c) in inv.containers.0.iter_mut().enumerate() {
        if crate::loot::nested::take_dirty(c) || snapshot {
            let msg = |include| {
                UpdateItemContainer { r#type: ty as i32, container: vec![save_container_with(c, include)] }
                    .to_bytes()
                    .unwrap_or_default()
            };
            match ty {
                moves::MAIN => sends.push((ty, MODE_LOCAL, msg(true))),
                moves::BELT => sends.push((ty, MODE_EVERYONE, msg(true))),
                _ => sends.extend([(ty, MODE_LOCAL, msg(true)), (ty, MODE_BUT_LOCAL, msg(false))]),
            }
        }
    }
    // UpdateContainer: a dirty container's send, then `InvalidateNetworkCache`.
    if !snapshot && !sends.is_empty() {
        super::net_cache::invalidate(world, player);
    }
    let subs = net
        .group
        .map(|g| world.resource::<Groups>().subscribers(g).to_vec())
        .unwrap_or_default();
    for (ty, mode, mut update) in sends {
        if crate::plugins::player_hooks::inventory_network_update(world, player, ty, mode, &mut update) {
            continue;
        }
        let to: Vec<_> = match mode {
            MODE_LOCAL => owner.into_iter().collect(),
            MODE_EVERYONE => subs.clone(),
            _ => subs.iter().copied().filter(|&c| Some(c) != owner).collect(),
        };
        let mut out = world.resource_mut::<Outbox>();
        for c in to {
            rpc::client_rpc(&mut out, c, net.id, UPDATED_ITEM_CONTAINER, update.clone());
        }
    }
}

// PlayerInventory.NetworkInventoryMode
const MODE_LOCAL: i32 = 0;
const MODE_EVERYONE: i32 = 1;
const MODE_BUT_LOCAL: i32 = 2;
