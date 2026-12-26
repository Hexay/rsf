//! Looting a container: `StorageContainer.RPC_OpenLoot` → `PlayerLoot` (the session, its
//! `UpdateLoot` RPC, the per-update `Check`), and taking items out through `MoveItem`.

use bevy_ecs::prelude::*;
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::PlayerUpdateLoot;

use super::LootInventory;
use super::player_loot::{LootRef, add_container, container, take_dirty};
use super::pickup::can_interact;
use crate::building::errors::show_toast;
use crate::entity::bounds::{distance, eyes_position};
use crate::entity::player::Player;
use crate::entity::rpc::client_rpc;
use crate::entity::saved::Restored;
use crate::entity::{NetworkDirty, Networkable, kill};
use crate::item::save::save_container;
use crate::net::Outbox;
use crate::sim::SimTime;
use crate::truth::{Prefabs, StringPool};

#[path = "panel_move.rs"]
mod take;
pub(crate) use super::player_loot::mark_dirty;
pub use take::move_from_loot;

pub const RPC_OPEN_LOOT: u32 = 331_989_034;
/// `BaseEntity.Flags.Open`.
const OPEN: i32 = 8;
/// `PlayerInventoryErrors.LootableDoesntExist`.
const LOOTABLE_DOESNT_EXIST: crate::building::errors::Phrase =
    ("error_lootabledoesntexist", "The lootable container no longer exists!");

/// `BasePlayer.inventory.loot`: the source, its `containers`, when the debounced update is due
/// (infinite: the `InvokeHandler` holds it).
#[derive(Component, Debug, Clone, Default)]
pub struct Looting {
    pub source: Option<Entity>,
    pub send_at: Option<f32>,
    pub containers: Vec<LootRef>,
}

/// port: StorageContainer.RPC_OpenLoot (guard IsVisibleTwoWay(3)) → PlayerOpenLoot — lootable
/// (barrels are not), interactable, not locked; `StartLootingEntity`, `Open`, `SendImmediate`,
/// `RPC_OpenLootPanel(panelName)` to the player.
#[crate::probe::hit]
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
    let lootable = super::hackable::is_lootable(world, target).or_else(|| crate::events::supply_drop::is_lootable(world, target)).unwrap_or(s.is_lootable);
    let visible = crate::rpc_surface::guards::test(world, player, target, RPC_OPEN_LOOT, crate::rpc_surface::Guard::IsVisibleTwoWay(3.0));
    if !visible || !lootable || !can_interact(world, player) || crate::combat::drop_loot::blocked_by_mountable(world, player) {
        return true;
    }
    if crate::deployable::mailbox::player_open_loot(world, target, player).is_none() {
        player_open_loot(world, player, target);
    }
    true
}

/// port: StorageContainer.PlayerOpenLoot — the storage's gates (`base::storage::can_open`), then
/// `StartLootingEntity`, `Open`, `SendImmediate` and `RPC_OpenLootPanel(panelName)`. `false`
/// when `storage` is no storage container with an inventory or a gate refused.
#[crate::probe::hit]
pub fn player_open_loot(world: &mut World, player: Entity, target: Entity) -> bool {
    open_loot_panel(world, player, target, None)
}

/// [`player_open_loot`] with `panelToOpen` (`None`: the prefab's `panelName`).
pub fn open_loot_panel(world: &mut World, player: Entity, target: Entity, panel: Option<&str>) -> bool {
    if crate::base::car_oven::is(world, target) {
        return crate::base::car_oven::player_open_loot(world, player, target);
    }
    crate::blueprints::research::opening(world, player, target);
    let opened = open_storage(world, player, target, panel);
    if crate::deployable::ctx::is(world, target, "ShopFront") {
        return crate::deployable::display::shopfront::player_open_loot(world, target, player, opened);
    }
    opened
}

/// `StorageContainer.PlayerOpenLoot` without its overrides.
pub(crate) fn open_storage(world: &mut World, player: Entity, target: Entity, panel: Option<&str>) -> bool {
    let Some(s) = world
        .get::<Networkable>(target)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .and_then(|p| p.fields.storage.clone())
    else {
        return false;
    };
    if crate::plugins::hooks::can_loot_entity(world, player, target) {
        return false;
    }
    if world.get::<LootInventory>(target).is_none() || !crate::base::storage::can_open(world, player, target) {
        return false;
    }
    clear(world, player);
    start_looting(world, player, target);
    set_open(world, target, true);
    add_container(world, player, LootRef::Inventory(target));
    send_update(world, player);
    open_panel(world, player, panel.filter(|p| !p.is_empty()).unwrap_or(&s.panel_name));
    true
}

/// port: PlayerLoot.StartLootingEntity — `entitySource` (the caller has cleared the previous
/// loot, whose update may still be due), MarkDirty, then OnLootEntity.
#[crate::probe::hit]
pub fn start_looting(world: &mut World, player: Entity, source: Entity) {
    let send_at = world.get::<Looting>(player).and_then(|l| l.send_at);
    world.entity_mut(player).insert(Looting { source: Some(source), send_at, ..Default::default() });
    crate::blueprints::research::looted_by(world, player, source);
    mark_dirty(world, player);
    crate::plugins::hooks::loot_entity(world, player, source);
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

pub(crate) fn set_open(world: &mut World, e: Entity, open: bool) {
    if world.get::<crate::building::block::Placed>(e).is_some() {
        // PlayerOpenLoot's StartSetFlags scope; PlayerStoppedLooting's SetFlagLocal (+ the update below)
        if open {
            crate::base::flags::set(world, e, OPEN, true);
        } else {
            crate::base::flags::set_local(world, e, OPEN, false);
        }
    } else {
        crate::deployable::ctx::set_local(world, e, OPEN, open);
    }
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
/// and `containers`, or neither once it ended.
#[crate::probe::hit]
pub(crate) fn send_update(world: &mut World, player: Entity) {
    let source = world.get::<Looting>(player).and_then(|l| l.source);
    if crate::plugins::player_hooks::loot_network_update(world, player, source) {
        return;
    }
    let mut msg = PlayerUpdateLoot::default();
    if let Some(s) = source {
        msg.entity_id = NetworkableId(world.get::<Networkable>(s).map_or(0, |n| n.id.0));
    }
    for c in world.get::<Looting>(player).map(|l| l.containers.clone()).unwrap_or_default() {
        // Sent as it is now: earlier changes need no update of their own.
        take_dirty(world, c);
        msg.containers.extend(container(world, c).map(save_container));
    }
    if world.get_mut::<Looting>(player).is_some_and(|mut l| l.send_at.take().is_some()) {
        crate::entity::invoke_handler::cancel_invoke(world, player, super::player_loot::SEND_UPDATE);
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

/// port: PlayerLoot.Clear — the closing update, `PlayerStoppedLooting` (Open off; an emptied
/// `destroyOnEmpty` container is gibbed).
#[crate::probe::hit]
pub fn clear(world: &mut World, player: Entity) {
    let Some(source) = world.get::<Looting>(player).and_then(|l| l.source) else {
        return;
    };
    crate::entity::loot_rads::has_closed_loot(world, player);
    crate::plugins::player_hooks::loot_end(world, player);
    if let Some(mut l) = world.get_mut::<Looting>(player) {
        l.source = None;
        l.containers.clear();
    }
    mark_dirty(world, player);
    if world.get_entity(source).is_err() || world.get::<Player>(source).is_some() {
        return;
    }
    crate::plugins::hooks::loot_entity_end(world, player, source);
    crate::blueprints::research::stopped_looting(world, source);
    if crate::combat::corpse_loot::is_corpse(world, source) {
        return crate::combat::corpse_loot::stopped_looting(world, source);
    }
    // a horse and a world item keep BaseEntity's empty PlayerStoppedLooting
    if super::world_loot::closed(world, source) || crate::combat::drop_loot::stopped_looting(world, source) || crate::vehicle::horse_inventory::loot::is_horse(world, source) {
        return;
    }
    if super::container_io::keeps_open(world, source)
        || crate::deployable::mailbox::player_stopped_looting(world, source, player)
        || !crate::deployable::display::shopfront::player_stopped_looting(world, source, player)
    {
        return;
    }
    crate::io::fog::player_stopped_looting(world, source);
    crate::deployable::excavator::player_stopped_looting(world, source, player);
    set_open(world, source, false);
    crate::deployable::car_lift::loot::player_stopped_looting(world, source, player);
    crate::deployable::display::vending_guard::stopped_looting(world, source, player);
    if crate::autoturret::brain(world, source).is_some() {
        crate::autoturret::weapon::player_stopped_looting(world, source);
    }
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
#[crate::probe::hit]
pub fn loot_tick(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let mut looters: Vec<(u64, Entity)> = crate::entity::net_cached::with_query::<(Entity, &Networkable, &Looting), (), _>(world, |q, world| {
        q.iter(world).map(|(e, n, _)| (n.id.0, e)).collect()
    });
    looters.sort_unstable();
    // ItemContainer.MarkDirty → onDirty → every looter's PlayerLoot.MarkDirty (an upkeep payment,
    // an oven cycle, a backpack's contents inside it: `loot::nested`), once per container.
    let mut dirty: Vec<(LootRef, bool)> = Vec::new();
    // TODO(exact): players', corpses' and horses' containers report no `onDirty` here.
    for &(_, p) in &looters {
        let Some(l) = world.get::<Looting>(p) else { continue };
        for c in l.containers.clone() {
            let changed = match dirty.iter().find(|(s, _)| *s == c) {
                Some(&(_, d)) => d,
                None => {
                    let d = take_dirty(world, c);
                    if d && let LootRef::Inventory(src) = c {
                        crate::deployable::display::on_loot_dirty(world, src);
                    }
                    dirty.push((c, d));
                    d
                }
            };
            if changed {
                mark_dirty(world, p);
            }
        }
    }
    for (_, p) in looters {
        if let Some(src) = world.get::<Looting>(p).and_then(|l| l.source) {
            let destroyed = world.get_entity(src).is_err();
            if destroyed {
                show_toast(world, p, LOOTABLE_DOESNT_EXIST, &[]);
            }
            let gone = destroyed
                || (super::source::get(world, src).is_none()
                    && !crate::persist::sleeper_loot::can_be_looted(world, src, p)
                    && !crate::combat::corpse_loot::is_corpse(world, src)
                    && !crate::vehicle::horse_inventory::loot::is_horse(world, src))
                || !crate::deployable::display::vending_invisible::can_be_looted(world, src)
                || !crate::vehicle::engine::heli_flares::can_be_looted(world, src)
                || !crate::deployable::car_lift::loot::can_be_looted(world, src)
                || !crate::base::storage::can_be_looted(world, src, p)
                || crate::entity::flags_port::is_transferring(world, src);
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
