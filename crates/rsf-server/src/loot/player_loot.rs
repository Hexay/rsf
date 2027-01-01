//! `PlayerLoot.containers` and the helpers over `panel::Looting`.

use bevy_ecs::prelude::*;

use super::panel::Looting;
use crate::base::mailbox::MailboxInput;
use crate::entity::Networkable;
use crate::entity::invoke_handler::{InvokeHandler, invoke_randomized};
use crate::entity::player_missions::{MissionEventPayload, process_mission_event};
use crate::item::ItemContainer;
use crate::sim::SimTime;

/// `BaseMission.MissionEventType.OPEN_STORAGE`.
const OPEN_STORAGE: i32 = 16;

/// An entry of `PlayerLoot.containers`: where that `ItemContainer` lives here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LootRef {
    /// The entity's `LootInventory` (`StorageContainer.inventory` and kin).
    Inventory(Entity),
    /// `ShopFront.customerInventory`.
    Customer(Entity),
    /// `Mailbox.InputContainer`.
    Input(Entity),
    /// A player's `PlayerInventory.containers[i]` (`RPC_LootPlayer`).
    Player(Entity, usize),
    /// `PlayerCorpse.containers[i]`.
    Corpse(Entity, usize),
    /// A horse's storage (`true`) or equipment.
    Horse(Entity, bool),
    /// A modular car's chassis container (`true`) or its modules'.
    Modular(Entity, bool),
    /// The contents of a `WorldItem`'s item.
    World(Entity),
    /// The container with this uid inside an item of the entity's `LootInventory` (a bench's recycle bin).
    Contents(Entity, u64),
}

impl LootRef {
    /// `ItemContainer.entityOwner`: a player's own containers and an item's contents have none.
    fn entity_owner(self) -> Option<Entity> {
        match self {
            LootRef::Player(..) | LootRef::World(_) | LootRef::Contents(..) => None,
            LootRef::Inventory(e) | LootRef::Customer(e) | LootRef::Input(e) | LootRef::Corpse(e, _) | LootRef::Horse(e, _) | LootRef::Modular(e, _) => Some(e),
        }
    }

    /// The looted entity.
    pub fn holder(self) -> Entity {
        match self {
            LootRef::Player(e, _) | LootRef::World(e) | LootRef::Contents(e, _) => e,
            LootRef::Inventory(e) | LootRef::Customer(e) | LootRef::Input(e) | LootRef::Corpse(e, _) | LootRef::Horse(e, _) | LootRef::Modular(e, _) => e,
        }
    }
}

/// `f` on the container [`container`] gives.
pub fn with_mut<R>(world: &mut World, c: LootRef, f: impl FnOnce(&mut ItemContainer) -> R) -> Option<R> {
    container(world, c)?;
    match c {
        LootRef::Inventory(e) => world.get_mut::<super::LootInventory>(e).map(|mut i| f(&mut i.0)),
        LootRef::Customer(e) => world.get_mut::<super::CustomerInventory>(e).map(|mut i| f(&mut i.0)),
        LootRef::Input(e) => world.get_mut::<MailboxInput>(e).map(|mut i| f(&mut i.0)),
        LootRef::Player(e, i) => world.get_mut::<crate::entity::inventory::PlayerInventory>(e).map(|mut inv| f(&mut inv.containers.0[i])),
        LootRef::Corpse(e, i) => world.get_mut::<crate::combat::corpse::PlayerCorpse>(e).map(|mut c| f(&mut c.containers[i])),
        LootRef::Horse(e, storage) => world
            .get_mut::<crate::vehicle::horse_inventory::HorseInventories>(e)
            .map(|mut inv| f(if storage { &mut inv.0 } else { &mut inv.1 })),
        LootRef::Modular(e, chassis) => world
            .get_mut::<crate::vehicle::modular_car::ModularInventory>(e)
            .map(|mut inv| f(if chassis { &mut inv.chassis } else { &mut inv.modules })),
        LootRef::World(e) => super::source::get_mut(world, None, e).map(|mut c| f(&mut c)),
        LootRef::Contents(e, uid) => super::nested::container_mut(&mut world.get_mut::<super::LootInventory>(e)?.0, uid).map(f),
    }
}

/// Settles `c`'s pending `MarkDirty`s and takes its `onDirty`; only the entity's own `inventory`
/// and `customerInventory` and a horse's two report one, and a world item's contents (which mark their item: `OnItemDirty`).
pub(super) fn take_dirty(world: &mut World, c: LootRef) -> bool {
    if let LootRef::World(e) = c {
        let dirty = super::source::get_mut(world, None, e).is_some_and(|mut i| super::nested::take_dirty(i.bypass_change_detection()));
        if dirty {
            crate::entity::world_item::on_item_dirty(world, e);
        }
        return dirty;
    }
    if let LootRef::Contents(e, uid) = c {
        crate::entity::contents_dirty::apply(world, e);
        let Some(mut inv) = world.get_mut::<super::LootInventory>(e) else { return false };
        let dirty = super::nested::container_mut(&mut inv.bypass_change_detection().0, uid).is_some_and(super::nested::take_dirty);
        // the parent chain: whoever loots the holder's own container still has its update due
        inv.bypass_change_detection().0.unsent |= dirty;
        return dirty;
    }
    let (LootRef::Inventory(e) | LootRef::Customer(e) | LootRef::Input(e) | LootRef::Horse(e, _)) = c else { return false };
    crate::entity::contents_dirty::apply(world, e);
    match c {
        LootRef::Horse(_, storage) => world
            .get_mut::<crate::vehicle::horse_inventory::HorseInventories>(e)
            .is_some_and(|mut i| super::nested::take_dirty(crate::vehicle::horse_inventory::loot::held_mut(&mut i, storage))),
        LootRef::Customer(_) => world.get_mut::<super::CustomerInventory>(e).is_some_and(|mut i| super::nested::take_dirty(&mut i.0)),
        LootRef::Input(_) => world.get_mut::<MailboxInput>(e).is_some_and(|mut i| super::nested::take_dirty(&mut i.0)),
        _ => world.get_mut::<super::LootInventory>(e).is_some_and(|mut i| super::nested::take_dirty(&mut i.0)),
    }
}

/// ItemContainer.MarkDirty → onDirty → every looter's PlayerLoot.MarkDirty (an upkeep payment,
/// an oven cycle, a backpack's contents inside it: `loot::nested`), once per container.
/// TODO(exact): players' and corpses' containers report no `onDirty` here.
pub(super) fn mark_looters(world: &mut World, looters: &[(u64, Entity)]) {
    let mut looted: Vec<(LootRef, Entity)> = Vec::new();
    for &(_, p) in looters {
        looted.extend(world.get::<Looting>(p).into_iter().flat_map(|l| &l.containers).map(|&c| (c, p)));
    }
    let mut dirty: Vec<(LootRef, bool)> = Vec::new();
    // A container inside an item first: taking its holder's clears it too.
    let nested = |c: LootRef| matches!(c, LootRef::Contents(..));
    for inside in [true, false] {
        for &(c, _) in looted.iter().filter(|(c, _)| nested(*c) == inside) {
            if dirty.iter().any(|(s, _)| *s == c) {
                continue;
            }
            let changed = take_dirty(world, c);
            match c {
                LootRef::Inventory(src) if changed => crate::deployable::display::on_loot_dirty(world, src),
                // OnInventoryDirty: Mailbox.Save networks this one
                LootRef::Input(src) if changed => crate::entity::net_cache::invalidate(world, src),
                _ => {}
            }
            dirty.push((c, changed));
        }
    }
    for (c, p) in looted {
        if dirty.contains(&(c, true)) {
            mark_dirty(world, p);
        }
    }
}

/// The container `c` names; `None` once its holder is gone.
pub fn container(world: &World, c: LootRef) -> Option<&ItemContainer> {
    match c {
        LootRef::Inventory(e) => world.get::<super::LootInventory>(e).map(|i| &i.0),
        LootRef::Customer(e) => world.get::<super::CustomerInventory>(e).map(|i| &i.0),
        LootRef::Input(e) => world.get::<MailboxInput>(e).map(|i| &i.0),
        LootRef::Player(e, i) => world
            .get::<crate::entity::inventory::PlayerInventory>(e)
            .filter(|_| world.get::<crate::entity::player::Player>(e).is_some())
            .map(|inv| &inv.containers.0[i]),
        LootRef::Corpse(e, i) => world.get::<crate::combat::corpse::PlayerCorpse>(e).map(|c| &c.containers[i]),
        LootRef::Horse(e, storage) => world
            .get::<crate::vehicle::horse_inventory::HorseInventories>(e)
            .map(|inv| if storage { &inv.0 } else { &inv.1 }),
        LootRef::Modular(e, chassis) => crate::vehicle::modular_car::edit::container(world, e, chassis),
        LootRef::World(e) => super::source::get(world, None, e),
        LootRef::Contents(e, uid) => super::nested::container(&world.get::<super::LootInventory>(e)?.0, uid),
    }
}

/// The one container a panel shows of its source's items (`LootRef::Contents`): the source's own is not looted.
pub fn opened_contents(world: &World, player: Entity) -> Option<u64> {
    let l = world.get::<Looting>(player)?;
    l.containers.iter().find_map(|c| if let LootRef::Contents(_, uid) = *c { Some(uid) } else { None })
}

/// port: PlayerLoot.AddContainer — into `containers` (its `onDirty` → `MarkDirty` is
/// `panel::loot_tick`'s scan), then `OPEN_STORAGE` for a container an entity owns.
#[crate::probe::hit]
pub fn add_container(world: &mut World, player: Entity, c: LootRef) {
    if container(world, c).is_none() {
        return;
    }
    let Some(mut l) = world.get_mut::<Looting>(player) else { return };
    l.containers.push(c);
    let Some(owner) = c.entity_owner() else { return };
    let payload = MissionEventPayload {
        uint_identifier: world.get::<Networkable>(owner).map_or(0, |n| n.prefab_id),
        network_identifier: world.get::<Networkable>(owner).map_or(0, |n| n.id.0),
        // TODO(exact): `transform.position` is the world position; this is the local one.
        world_position: crate::entity::bounds::position(world, owner).unwrap_or_default(),
        ..Default::default()
    };
    process_mission_event(world, player, OPEN_STORAGE, &payload, 0.0);
}

/// port: PlayerLoot.IsLooting() — `containers.Count > 0`.
#[crate::probe::hit]
pub fn is_looting(world: &World, player: Entity) -> bool {
    world.get::<Looting>(player).is_some_and(|l| !l.containers.is_empty())
}

pub const SEND_UPDATE: &str = "PlayerLoot.SendUpdate";

/// The due `SendUpdate`s without lockstep's handler, in InvokeHandler.LateUpdate's slot: after Update's work queues (food spoiling).
pub fn late_send_updates(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let mut due: Vec<(u64, Entity)> = crate::entity::net_cached::with_query::<(Entity, &Networkable, &Looting), (), _>(world, |q, world| {
        q.iter(world).filter(|(_, _, l)| l.send_at.is_some_and(|t| t <= now)).map(|(e, n, _)| (n.id.0, e)).collect()
    });
    due.sort_unstable();
    for (_, p) in due {
        super::panel::send_update(world, p);
    }
}

/// port: PlayerLoot.MarkDirty — one update 0.1 s later: on lockstep's handler, else [`late_send_updates`]'.
#[crate::probe::hit]
pub(crate) fn mark_dirty(world: &mut World, player: Entity) {
    let handler = world.contains_resource::<InvokeHandler>();
    let at = if handler { f32::INFINITY } else { world.resource::<SimTime>().seconds() + 0.1 };
    let Some(mut l) = world.get_mut::<Looting>(player).filter(|l| l.send_at.is_none()) else { return };
    l.send_at = Some(at);
    if handler {
        invoke_randomized(world, player, SEND_UPDATE, 0.1, -1.0, 0.0);
    }
}

/// port: PlayerLoot.SendImmediate — `send_update` cancels the debounced update.
#[crate::probe::hit]
pub fn send_immediate(world: &mut World, player: Entity) {
    super::panel::send_update(world, player);
}

/// The handler's `SendUpdate`, its invoke already off the list.
pub fn run_send_update(world: &mut World, player: Entity) {
    if let Some(mut l) = world.get_mut::<Looting>(player) {
        l.send_at = None;
    }
    super::panel::send_update(world, player);
}

/// port: PlayerLoot.FindItem — the first valid item with `uid` in the looted containers.
#[crate::probe::hit]
pub fn find_item(world: &World, player: Entity, uid: u64) -> Option<&crate::item::Item> {
    // TODO(exact): `Check()` first; ours runs it for every looter in `panel::loot_tick`.
    // TODO(exact): needs ItemContainer.FindItemByUID (nested contents) / Item.IsValid.
    world
        .get::<Looting>(player)?
        .containers
        .iter()
        .filter_map(|&c| container(world, c))
        .find_map(|c| c.items.iter().find(|i| i.uid == uid))
}
