//! Looting a container: `StorageContainer.RPC_OpenLoot` → `PlayerLoot` (the session, its
//! `UpdateLoot` RPC, the per-update `Check`), and taking items out through `MoveItem`.

use bevy_ecs::prelude::*;
use rsf_net::{NetReader, NetResult};
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::PlayerUpdateLoot;

use super::LootInventory;
use super::pickup::can_interact;
use crate::building::errors::show_toast;
use crate::entity::bounds::{distance, eyes_position};
use crate::entity::guards::is_visible_two_way;
use crate::entity::inventory::{PlayerInventory, server_update};
use crate::entity::player::Player;
use crate::entity::rpc::client_rpc;
use crate::entity::saved::Restored;
use crate::entity::{NetworkDirty, Networkable, kill};
use crate::item::moves::{MoveOpts, Moving};
use crate::item::save::save_container;
use crate::net::Outbox;
use crate::sim::SimTime;
use crate::truth::{ItemDefinitions, Prefabs, StringPool};

pub const RPC_OPEN_LOOT: u32 = 331_989_034;
/// `BaseEntity.Flags.Open`.
const OPEN: i32 = 8;
/// `PlayerInventoryErrors.LootableDoesntExist`.
const LOOTABLE_DOESNT_EXIST: crate::building::errors::Phrase =
    ("error_lootabledoesntexist", "The lootable container no longer exists!");

/// `BasePlayer.inventory.loot`: the entity being looted and when the debounced update is due.
#[derive(Component, Debug, Clone)]
pub struct Looting {
    pub source: Option<Entity>,
    pub send_at: Option<f32>,
}

/// port: StorageContainer.RPC_OpenLoot (guard IsVisibleTwoWay(3)) → PlayerOpenLoot — lootable
/// (barrels are not), interactable, not locked; `StartLootingEntity`, `Open`, `SendImmediate`,
/// `RPC_OpenLootPanel(panelName)` to the player.
pub fn rpc_open_loot(world: &mut World, player: Entity, target: Entity) -> bool {
    let Some(s) = world
        .get::<Networkable>(target)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .and_then(|p| p.fields.storage.clone())
    else {
        return false;
    };
    if world.get::<LootInventory>(target).is_none() {
        return true;
    }
    if !is_visible_two_way(world, target, player, 3.0) || !s.is_lootable || !can_interact(world, player) {
        return true;
    }
    player_open_loot(world, player, target);
    true
}

/// port: StorageContainer.PlayerOpenLoot — the storage's gates (`base::storage::can_open`), then
/// `StartLootingEntity`, `Open`, `SendImmediate` and `RPC_OpenLootPanel(panelName)`. `false`
/// when `storage` is no storage container with an inventory or a gate refused.
pub fn player_open_loot(world: &mut World, player: Entity, target: Entity) -> bool {
    let Some(s) = world
        .get::<Networkable>(target)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .and_then(|p| p.fields.storage.clone())
    else {
        return false;
    };
    if world.get::<LootInventory>(target).is_none() || !crate::base::storage::can_open(world, player, target) {
        return false;
    }
    clear(world, player);
    world.entity_mut(player).insert(Looting {
        source: Some(target),
        send_at: None,
    });
    set_open(world, target, true);
    send_update(world, player);
    open_panel(world, player, &s.panel_name);
    true
}

/// `RPC_OpenLootPanel(panel)` to the looter.
pub(crate) fn open_panel(world: &mut World, player: Entity, panel: &str) {
    let (Some(conn), Some(id)) = (
        world.get::<Player>(player).and_then(|p| p.owner),
        world.get::<Networkable>(player).map(|n| n.id),
    ) else {
        return;
    };
    let mut args = (panel.len() as u32).to_le_bytes().to_vec();
    args.extend(panel.as_bytes());
    let name = world.resource::<StringPool>().get("RPC_OpenLootPanel");
    client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name, args);
}

fn set_open(world: &mut World, e: Entity, open: bool) {
    crate::building::block::set_flag(world, e, OPEN, open);
    if let Some(mut r) = world.get_mut::<Restored>(e)
        && let Some(b) = r.0.base_entity.as_mut()
    {
        b.flags = if open {
            b.flags | OPEN
        } else {
            b.flags & !OPEN
        };
    }
    world.entity_mut(e).insert(NetworkDirty);
}

/// port: PlayerLoot.SendUpdate — `UpdateLoot(PlayerUpdateLoot)` to the looter: the source's id
/// and containers (a sleeper's three: `persist::sleeper_loot`), or neither once it ended.
pub(crate) fn send_update(world: &mut World, player: Entity) {
    let source = world.get::<Looting>(player).and_then(|l| l.source);
    let mut msg = PlayerUpdateLoot::default();
    if let Some(s) = source {
        msg.entity_id = NetworkableId(world.get::<Networkable>(s).map_or(0, |n| n.id.0));
        if let Some(mut inv) = world.get_mut::<LootInventory>(s) {
            // Sent as it is now: earlier changes need no update of their own.
            super::nested::take_dirty(&mut inv.0);
            msg.containers.push(save_container(&inv.0));
        }
        msg.containers
            .extend(crate::persist::sleeper_loot::containers(world, s));
        msg.containers.extend(crate::combat::corpse_loot::containers(world, s));
    }
    if let Some(mut l) = world.get_mut::<Looting>(player) {
        l.send_at = None;
    }
    let (Some(conn), Some(id)) = (
        world.get::<Player>(player).and_then(|p| p.owner),
        world.get::<Networkable>(player).map(|n| n.id),
    ) else {
        return;
    };
    let name = world.resource::<StringPool>().get("UpdateLoot");
    let args = msg.to_bytes().unwrap_or_default();
    client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name, args);
}

/// port: PlayerLoot.MarkDirty — one update 0.1 s later.
pub(crate) fn mark_dirty(world: &mut World, player: Entity) {
    let now = world.resource::<SimTime>().seconds();
    if let Some(mut l) = world.get_mut::<Looting>(player)
        && l.send_at.is_none()
    {
        l.send_at = Some(now + 0.1);
    }
}

/// port: PlayerLoot.Clear — the closing update, `PlayerStoppedLooting` (Open off; an emptied
/// `destroyOnEmpty` container is gibbed).
pub fn clear(world: &mut World, player: Entity) {
    let Some(source) = world.get::<Looting>(player).and_then(|l| l.source) else {
        return;
    };
    if let Some(mut l) = world.get_mut::<Looting>(player) {
        l.source = None;
    }
    mark_dirty(world, player);
    if world.get_entity(source).is_err() || world.get::<Player>(source).is_some() {
        return;
    }
    if crate::combat::corpse_loot::is_corpse(world, source) {
        return crate::combat::corpse_loot::stopped_looting(world, source);
    }
    set_open(world, source, false);
    crate::deployable::player_stopped_looting(world, source, player);
    let empty = world
        .get::<LootInventory>(source)
        .is_some_and(|c| c.0.items.is_empty());
    // LootContainer.PlayerStoppedLooting; a plain StorageContainer only closes.
    let destroy = world
        .get::<Networkable>(source)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .filter(|p| p.is("LootContainer"))
        .and_then(|p| p.fields.storage.as_ref().map(|s| s.destroy_on_empty))
        .unwrap_or(false);
    if empty && destroy {
        kill::kill_mode(world, source, rsf_net::DestroyMode::GIB);
    }
}

/// port: PlayerLoot.Check, plus the debounced `SendUpdate` (every frame): the source destroyed
/// (with `PlayerInventoryErrors.LootableDoesntExist`), unlootable or more than 3 m from the eyes
/// ends the session.
pub fn loot_tick(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let mut looters: Vec<(u64, Entity)> = world
        .query::<(Entity, &Networkable, &Looting)>()
        .iter(world)
        .map(|(e, n, _)| (n.id.0, e))
        .collect();
    looters.sort_unstable();
    // ItemContainer.MarkDirty → onDirty → every looter's PlayerLoot.MarkDirty (an upkeep payment,
    // an oven cycle, a backpack's contents inside it: `loot::nested`), once per container.
    let mut dirty: Vec<(Entity, bool)> = Vec::new();
    for &(_, p) in &looters {
        let Some(src) = world.get::<Looting>(p).and_then(|l| l.source) else { continue };
        let changed = match dirty.iter().find(|(s, _)| *s == src) {
            Some(&(_, d)) => d,
            None => {
                let d = world.get_mut::<LootInventory>(src).is_some_and(|mut c| super::nested::take_dirty(&mut c.0));
                dirty.push((src, d));
                d
            }
        };
        if changed {
            mark_dirty(world, p);
        }
    }
    for (_, p) in looters {
        if let Some(src) = world.get::<Looting>(p).and_then(|l| l.source) {
            let destroyed = world.get_entity(src).is_err();
            if destroyed {
                show_toast(world, p, LOOTABLE_DOESNT_EXIST, &[]);
            }
            let gone = destroyed
                || (world.get::<LootInventory>(src).is_none()
                    && !crate::persist::sleeper_loot::can_be_looted(world, src, p)
                    && !crate::combat::corpse_loot::is_corpse(world, src));
            if gone || distance(world, src, eyes_position(world, p)) > 3.0 {
                clear(world, p);
            }
        }
        if world
            .get::<Looting>(p)
            .and_then(|l| l.send_at)
            .is_some_and(|t| t <= now)
        {
            send_update(world, p);
        }
    }
}

/// port: PlayerInventory.MoveItem for an item in the open loot container (`loot.FindItem`): to
/// the given player container (or the ideal one), split to `amount`. `false` when the item is
/// not loot (the caller's normal path). Args as MoveItem.
pub fn move_from_loot(world: &mut World, player: Entity, args: &[u8]) -> NetResult<bool> {
    let mut r = NetReader::new(args);
    let (uid, container, slot) = (r.u64()?, r.u64()?, i32::from(r.i8()?));
    let amount = r.u32()? as i32;
    let _modifier = r.i32()?;
    let Some(src) = world.get::<Looting>(player).and_then(|l| l.source) else {
        return Ok(false);
    };
    if world.get_entity(src).is_err() || distance(world, src, eyes_position(world, player)) > 3.0 {
        clear(world, player);
        return Ok(false);
    }
    let Some(LootInventory(mut c)) = world.get::<LootInventory>(src).cloned() else {
        let moved = crate::persist::sleeper_loot::move_from(world, player, src, uid, container, slot, amount)
            || crate::combat::corpse_loot::move_from(world, player, src, uid, container, slot, amount);
        return Ok(moved);
    };
    let root_locked = c.is_locked();
    // PlayerLoot.FindItem: nested contents too (an item in a backpack inside the box).
    let Some(holder) = super::nested::holder_mut(&mut c, uid) else {
        return Ok(false);
    };
    let Some(mut item) = holder.find(uid).map(|i| holder.items[i].clone()) else {
        return Ok(false);
    };
    if slot < -1 || root_locked || holder.is_locked() {
        return Ok(true);
    }
    let take = if amount <= 0 {
        item.amount
    } else {
        amount.clamp(1, item.amount)
    };
    let left = item.amount - take;
    let to = world
        .get::<PlayerInventory>(player)
        .and_then(|inv| inv.containers.container_of_uid(container));
    if left == 0
        && let Some(to) = to
        && super::swap::from_loot(world, player, src, uid, to, slot)
    {
        crate::base::storage::after_take(world, src);
        server_update(world, player);
        return Ok(true);
    }
    item.amount = take;
    if left > 0 {
        // Item.SplitItem: the part taken is a new item.
        item.uid = world.resource_mut::<crate::entity::NetIds>().take().0;
    }
    crate::base::storage::taken_out(world, src, &mut item, left > 0);
    let moved_uid = item.uid;
    let rest = world.resource_scope(|world, defs: Mut<ItemDefinitions>| {
        let mut inv = world.get_mut::<PlayerInventory>(player)?;
        let res = match to {
            Some(to) => inv
                .containers
                .move_to_container(&defs, Moving::Loose(item), to, slot, MoveOpts::default())
                .map(|_| ()),
            None => inv.containers.give(&defs, item, None),
        };
        res.err()
    });
    let given = take - rest.as_ref().map_or(0, |r| r.amount);
    if given > 0
        && let Some(mut inv) = world.get_mut::<LootInventory>(src)
        && let Some(h) = super::nested::holder_mut(&mut inv.0, uid)
        && let Some(i) = h.find(uid)
    {
        if left + rest.map_or(0, |r| r.amount) == 0 {
            h.items.remove(i);
        } else {
            h.items[i].amount -= given;
        }
        h.dirty = true;
        mark_dirty(world, player);
        crate::entity::held_parent::on_given_to_player(world, player, moved_uid);
        crate::base::storage::after_take(world, src);
    }
    server_update(world, player);
    Ok(true)
}
