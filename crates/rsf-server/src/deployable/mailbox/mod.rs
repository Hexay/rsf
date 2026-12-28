//! Mailboxes, drop boxes and apartment mailboxes on `rsf_deploy::mailbox` (docs/server/DEPLOYABLES.md
//! § Mailboxes): `RPC_Submit`, the full flag on every item added or removed, the owner's panel,
//! `PlayerStoppedLooting`, `ApartmentMailbox.Save`. The InputContainer is `base::mailbox`'s.

mod env;
pub mod scenario;

use bevy_ecs::prelude::*;
use rsf_deploy::mailbox::{self, Kind, Mailbox, MailboxDef};
use rsf_proto::generated::protobuf::{ApartmentMailbox, Entity as ProtoEntity};

use super::Handler;
use crate::deployable::ctx::{self, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::loot::player_loot::LootRef;
use crate::truth::ItemDefinitions;
pub use env::WorldEnv;

pub fn handler(key: &str) -> Option<Handler> {
    (key == "Mailbox.RPC_Submit").then_some(rpc_submit as Handler)
}

fn kind(world: &World, e: Entity) -> Option<Kind> {
    let p = ctx::prefab(world, e)?;
    p.fields.base.mailbox.as_ref()?;
    Some(if p.is("DropBox") {
        Kind::DropBox
    } else if p.is("ApartmentMailbox") {
        Kind::ApartmentMailbox
    } else {
        Kind::Mailbox
    })
}

/// `e`'s mailbox now (`None`: not a mailbox).
pub fn model(world: &World, e: Entity) -> Option<Mailbox> {
    let kind = kind(world, e)?;
    let p = ctx::prefab(world, e)?;
    let f = p.fields.base.mailbox.as_ref()?;
    let defs = world.resource::<ItemDefinitions>();
    let def = MailboxDef {
        should_mark_as_full: f.should_mark_as_full,
        auto_submit_when_closed: f.auto_submit_when_closed,
        allowed_items: p.fields.base.storage_allowed_items.iter().filter_map(|s| defs.by_name(s).map(|d| d.itemid)).collect(),
        owner_panel: f.owner_panel.clone(),
    };
    Some(Mailbox { id: ctx::net_id(world, e), kind, flags: ctx::flags(world, e), def })
}

/// Runs `f` on `e`'s mailbox; `None` when `e` is no mailbox.
pub fn with_mailbox<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut WorldEnv, &mut Mailbox) -> R) -> Option<R> {
    let mut m = model(world, e)?;
    Some(f(&mut WorldEnv(world), &mut m))
}

fn player_of(world: &World, p: Entity) -> (u64, u64) {
    (ctx::net_id(world, p), ctx::userid(world, p))
}

/// port: Mailbox.RPC_Submit
#[crate::probe::hit]
fn rpc_submit(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let p = player_of(world, rpc.player);
    with_mailbox(world, rpc.target, |env, m| mailbox::rpc_submit(env, m, p));
    Ok(())
}

/// port: Mailbox.OnItemAddedOrRemoved — after a player's move in or out of either container.
#[crate::probe::hit]
pub fn on_item_added_or_removed(world: &mut World, e: Entity, added: bool) {
    with_mailbox(world, e, |env, m| mailbox::on_item_added_or_removed(env, m, added));
}

/// port: Mailbox.PlayerStoppedLooting — `true` when `e` is a mailbox (it closed it).
#[crate::probe::hit]
pub fn player_stopped_looting(world: &mut World, e: Entity, player: Entity) -> bool {
    let p = player_of(world, player);
    with_mailbox(world, e, |env, m| mailbox::player_stopped_looting(env, m, p)).is_some()
}

/// port: Mailbox.PlayerOpenLoot — an owner opens `ownerPanel` on the inventory; a
/// visitor `panelName` unless `CanOpenLootPanel` refuses (a full box). `None`: no mailbox, or a
/// visitor's open, left to the storage's.
#[crate::probe::hit]
pub fn player_open_loot(world: &mut World, e: Entity, player: Entity) -> Option<bool> {
    let p = player_of(world, player);
    let panel = ctx::prefab(world, e).and_then(|i| i.fields.storage.as_ref().map(|s| s.panel_name.clone())).unwrap_or_default();
    with_mailbox(world, e, |env, m| {
        if mailbox::loots_inventory(env, m, p) {
            return Some(mailbox::player_open_loot(env, m, p, ""));
        }
        (!mailbox::can_open_loot_panel(env, m, p, &panel)).then_some(false)
    })
    .flatten()
}

/// `e` is a mailbox and `player` not its owner.
pub fn is_visitor(world: &mut World, e: Entity, player: Entity) -> bool {
    let p = player_of(world, player);
    with_mailbox(world, e, |env, m| !mailbox::loots_inventory(env, m, p)).unwrap_or(false)
}

/// port: Mailbox.AddContainers — a visitor's is the InputContainer; `StorageContainer`'s for the rest.
#[crate::probe::hit]
pub fn looted_container(world: &mut World, e: Entity, player: Entity) -> LootRef {
    if is_visitor(world, e, player) { LootRef::Input(e) } else { LootRef::Inventory(e) }
}

/// port: Mailbox.ItemFilter — `None`: `StorageContainer.ItemFilter`.
#[crate::probe::hit]
pub fn item_filter(world: &World, e: Entity, itemid: i32) -> Option<bool> {
    let allowed = model(world, e)?.def.allowed_items;
    (!allowed.is_empty()).then(|| allowed.contains(&itemid))
}

/// port: ApartmentMailbox.Save — `roomNumber` (the prefab's), no `Room`.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if kind(world, e) != Some(Kind::ApartmentMailbox) {
        return;
    }
    msg.apartment_mailbox = Some(Box::new(ApartmentMailbox { room_number: Some(String::new()), ..Default::default() }));
}
