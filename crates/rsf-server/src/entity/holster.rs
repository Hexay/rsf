//! Weapons shown on the body while holstered: HeldEntity's visibility states and
//! `PlayerInventory.UpdatedVisibleHolsteredItems` (`server.showHolsteredItems` true, vanilla's
//! default). Backpack contents are not ported.

use bevy_ecs::prelude::*;
use rsf_deploy::racks::held;

#[path = "holster_env.rs"]
mod env;
pub use env::update_shield_state;

use super::held::{Held, entity_flags, hand_bone, owner_player, set_limit_networking};
use super::inventory::PlayerInventory;
use super::invoke::Invoke;
use super::net_cached::with_query;
use super::{NetId, NetIndex, NetworkDirty, Networkable};
use crate::truth::prefabs::{HolsterInfo, HolsterSlot};
use crate::truth::{ItemDefinitions, Prefabs};

/// `HeldEntity.heldEntityVisState` (no `GenericVis`: nothing calls `SetGenericVisible`; a new
/// held entity leaves `UNSET` at once, `SetupHeldEntity` → `SetHeld(false)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vis {
    Invis,
    Hand,
    Holster,
}

/// `OnItemAddedOrRemoved`'s `Invoke(UpdatedVisibleHolsteredItems, 0.1f)`.
const UPDATE_DELAY: f32 = 0.1;

/// `containerWear`'s index in `PlayerInventory::containers`: a shield is shown only from there.
const WEAR: usize = 2;

/// port: HeldEntity.UpdateVisiblity_Invis — `SetParent(GetOwnerPlayer(), handBone)`,
/// limitNetworking, Disabled. A dead owner is no `GetOwnerPlayer`: the entity is unparented first,
/// so it leaves the owner's group for its local pose's cell before the limit starts (a death's
/// holstered weapon: one `EntityDestroy` per viewer, not the limit's and Limbo's).
#[crate::probe::hit]
pub fn update_visibility_invis(world: &mut World, e: Entity) -> bool {
    if world.get::<Held>(e).is_none_or(|h| h.vis == Vis::Invis) {
        return false;
    }
    let dead_owner = owner_player(world, e).is_some() && super::held_port::get_owner_player(world, e).is_none();
    if dead_owner {
        unparent_to_cell(world, e);
    } else if super::held_port::get_owner_player(world, e).is_some() {
        let owner = world.get::<Held>(e).and_then(|h| h.owner);
        crate::children::links::relink_ids(world, e, owner, owner);
    }
    let bone = hand_bone(world, e);
    let Some(mut h) = world.get_mut::<Held>(e) else {
        return false;
    };
    h.vis = Vis::Invis;
    h.bone = bone;
    h.flags |= entity_flags::DISABLED;
    super::held::end_set_parent(world, e);
    set_limit_networking(world, e, true);
    world.entity_mut(e).insert(NetworkDirty);
    true
}

/// port: BaseEntity.SetParent(BaseEntity,bool,bool) (null) of an unlimited held entity — `transform.SetParent(null,
/// false)` keeps the local pose as the world one, and `UpdateNetworkGroup` moves it to that cell.
#[crate::probe::hit]
fn unparent_to_cell(world: &mut World, e: Entity) {
    let was = world.get_mut::<Held>(e).and_then(|mut h| h.owner.take());
    crate::children::links::relink_ids(world, e, was, None);
    let cell = super::regroup::grid_group(world, e);
    if super::held_children::switch_group(world, e, cell) {
        super::network::send_network_group_change(world, e);
    }
}

pub(super) fn holster_info(world: &World, e: Entity) -> Option<HolsterInfo> {
    let n = world.get::<Networkable>(e)?;
    world.resource::<Prefabs>().get(n.prefab_id)?.holster
}

/// port: HeldEntity.UpdateHeldItemVisibility — in the owner's hand, on its holster bone, or
/// hidden; the owner is `GetOwnerPlayer` (a live player or NPC player).
#[crate::probe::hit]
pub fn update_held_item_visibility(world: &mut World, e: Entity) {
    let Some(p) = super::held_port::get_owner_player(world, e) else {
        update_visibility_invis(world, e);
        return;
    };
    let in_hand = active_held(world, p) == Some(e) || super::held_port::is_shield(world, e) && super::held_port::is_deployed(world, e);
    let holstered = world.get::<Held>(e).is_some_and(|h| h.holster_visible);
    if in_hand {
        env::show(world, e, held::update_visibility_hand);
    } else if holstered {
        env::show(world, e, held::update_visibility_holster);
    } else {
        update_visibility_invis(world, e);
    }
}

/// port: HeldEntity.SetVisibleWhileHolstered
#[crate::probe::hit]
fn set_visible_while_holstered(world: &mut World, e: Entity, visible: bool) {
    if !holster_info(world, e).is_some_and(|h| h.display_when_holstered) {
        return;
    }
    if let Some(mut h) = world.get_mut::<Held>(e) {
        h.holster_visible = visible;
    }
    update_held_item_visibility(world, e);
}

/// `BasePlayer.GetHeldEntity`: the active item's held entity.
pub(crate) fn active_held(world: &World, player: Entity) -> Option<Entity> {
    let id = world.get::<PlayerInventory>(player)?.active()?.held_entity;
    world.resource::<NetIndex>().0.get(&NetId(id)).copied()
}

/// `GetHeldEntity().hostileScore` (0 with nothing held).
pub(crate) fn held_hostile_score(world: &World, player: Entity) -> f32 {
    let held = active_held(world, player).and_then(|e| world.get::<crate::entity::Networkable>(e));
    held.and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id)).map_or(0.0, |p| p.hostile_score)
}

/// port: PlayerInventory.UpdatedVisibleHolsteredItems — every holdable item's held entity that
/// is a `HeldEntity` (a weapon mod's is not: it would shift the unstable sort) (main, belt, wear
/// in `itemList` order; a shield only from wear), most hostile first (`List.Sort`, unstable); per
/// holster slot the first one not deployed is shown, the rest hidden. Then the held item's shield state.
#[crate::probe::hit]
pub fn updated_visible_holstered_items(world: &mut World, player: Entity) {
    let Some(inv) = world.get::<PlayerInventory>(player) else {
        return;
    };
    let defs = world.resource::<ItemDefinitions>();
    let index = &world.resource::<NetIndex>().0;
    let prefabs = world.resource::<Prefabs>();
    let mut held: Vec<(Entity, f32)> = inv
        .containers
        .0
        .iter()
        .enumerate()
        .flat_map(|(ci, c)| c.items.iter().map(move |i| (ci, i)))
        .filter(|(_, i)| i.held_entity != 0 && defs.get(i.itemid).is_some_and(|d| d.held_entity.is_some()))
        .filter_map(|(ci, i)| Some((ci, index.get(&NetId(i.held_entity)).copied()?)))
        .filter(|&(ci, e)| world.get::<Held>(e).is_some() && super::held::is_held_entity(world, e) && (ci == WEAR || !super::held_port::is_shield(world, e)))
        .map(|(_, e)| e)
        .map(|e| {
            let score = world
                .get::<Networkable>(e)
                .and_then(|n| prefabs.get(n.prefab_id))
                .map_or(0.0, |p| p.hostile_score);
            (e, score)
        })
        .collect();
    // CompareHostility: higher score first, ties equal.
    crate::math::dotnet_sort::sort_by(&mut held, |a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut free = [true; 4];
    for (e, _) in held {
        let Some(info) = holster_info(world, e).filter(|h| h.display_when_holstered) else {
            continue;
        };
        let deployed = world.get::<Held>(e).is_some_and(|h| h.flags & entity_flags::HELD != 0);
        let slot = match info.slot {
            HolsterSlot::BACK_SHIELD => 0,
            HolsterSlot::BACK => 1,
            HolsterSlot::RIGHT_THIGH => 2,
            HolsterSlot::LEFT_THIGH => 3,
        };
        let show = free[slot] && !deployed;
        if show {
            free[slot] = false;
        }
        set_visible_while_holstered(world, e, show);
    }
    if let Some(held) = super::player_held::get_held_entity(world, player) {
        update_shield_state(world, held, true);
    }
}

/// The holdable items a player's containers held at the end of the last frame:
/// `(container, item uid, itemid)`, sorted.
#[derive(Component, Debug, Clone, Default, PartialEq)]
pub struct Holdables(Vec<(usize, u64, i32)>);

/// port: PlayerInventory.OnItemAddedOrRemoved's holdable parts — a holdable item entering or
/// leaving main, belt or wear (re)schedules `UpdatedVisibleHolsteredItems` 0.1 s out, and one
/// entering shows the sash (`sash::on_item_added`). Detected from the containers' contents after
/// each message, for the players it touched ([`watch_touched`]: arrival order, as vanilla's in-RPC Invoke) and
/// at the end of each frame (query order, for the rest); moves within one container are not
/// add/removes. A player's first frame only records them (loaded and new inventories).
#[crate::probe::hit]
pub fn watch_holdables(world: &mut World) {
    type Q = (Entity, &'static PlayerInventory, Option<&'static Holdables>);
    let now: Vec<(Entity, Holdables, Option<Holdables>)> = with_query::<Q, (), _>(world, |q, world| {
        let defs = world.resource::<ItemDefinitions>();
        q.iter(world)
            .map(|(e, inv, old)| (e, holdables(defs, inv), old.cloned()))
            .filter(|(_, new, old)| old.as_ref() != Some(new))
            .collect()
    });
    apply(world, now);
}

/// [`watch_holdables`] for the players whose inventory one message touched (changed after `since`).
/// TODO(exact): vanilla Invokes per add/remove, so a message whose net holdables are unchanged
/// (added then removed) still re-times the pending invoke; and two players touched by one message
/// go in query order, not the order of their adds/removes.
pub fn watch_touched(world: &mut World, since: bevy_ecs::change_detection::Tick) {
    use bevy_ecs::change_detection::DetectChanges;
    let now = world.read_change_tick();
    type Q = (Entity, Ref<'static, PlayerInventory>, &'static Holdables);
    let touched: Vec<(Entity, Holdables, Option<Holdables>)> = with_query::<Q, (), _>(world, |q, world| {
        let defs = world.resource::<ItemDefinitions>();
        q.iter(world)
            .filter(|(_, inv, _)| inv.last_changed().is_newer_than(since, now))
            .map(|(e, inv, old)| (e, holdables(defs, &inv), Some(old.clone())))
            .filter(|(_, new, old)| old.as_ref() != Some(new))
            .collect()
    });
    apply(world, touched);
}

/// [`watch_holdables`] for one player at the add itself: a player-only item's OnItemAddedOrRemoved
/// comes before OnParentChanged creates its held entity.
pub fn watch_added(world: &mut World, player: Entity) {
    let (Some(old), Some(inv)) = (world.get::<Holdables>(player).cloned(), world.get::<PlayerInventory>(player)) else { return };
    let new = holdables(world.resource::<ItemDefinitions>(), inv);
    if new != old {
        apply(world, vec![(player, new, Some(old))]);
    }
}

fn holdables(defs: &ItemDefinitions, inv: &PlayerInventory) -> Holdables {
    let mut v: Vec<(usize, u64, i32)> = inv
        .containers
        .0
        .iter()
        .enumerate()
        .flat_map(|(ci, c)| c.items.iter().map(move |i| (ci, i)))
        .filter(|(_, i)| defs.get(i.itemid).is_some_and(|d| d.held_entity.is_some()))
        .map(|(ci, i)| (ci, i.uid, i.itemid))
        .collect();
    v.sort_unstable();
    Holdables(v)
}

fn apply(world: &mut World, now: Vec<(Entity, Holdables, Option<Holdables>)>) {
    for (e, new, old) in now {
        world.entity_mut(e).insert(new.clone());
        let Some(old) = old else { continue };
        super::invoke_lockstep::invoke(world, e, Invoke::UpdatedVisibleHolsteredItems, UPDATE_DELAY);
        for &(_, _, itemid) in new.0.iter().filter(|x| !old.0.contains(x)) {
            super::sash::on_item_added(world, e, itemid);
        }
    }
}

/// port: PlayerInventory.OnItemAddedOrRemoved's holdable invoke for an item given or removed before
/// the player's first [`watch_holdables`] snapshot (an NPC's loadout at spawn, a boat crew's cleared one).
#[crate::probe::hit]
pub fn on_added_removed_before_watch(world: &mut World, e: Entity, itemid: i32) {
    if world.resource::<ItemDefinitions>().get(itemid).is_some_and(|d| d.held_entity.is_some()) {
        queue_update(world, e);
    }
}

/// `Invoke(UpdatedVisibleHolsteredItems, 0.1f)`: a pending one is re-timed.
pub fn queue_update(world: &mut World, e: Entity) {
    super::invoke_lockstep::invoke(world, e, Invoke::UpdatedVisibleHolsteredItems, UPDATE_DELAY);
}

/// port: HeldEntity.PostServerLoad's state for a save of a running server (`SpawnPins::live_save`):
/// the visibility the record shows instead of `InitOwnerPlayer`'s hidden one.
#[crate::probe::hit]
pub fn restore_saved_visibility(world: &mut World, e: Entity) {
    let hand = hand_bone(world, e);
    let holster = holster_info(world, e).map(|h| h.bone);
    let Some(mut h) = world.get_mut::<Held>(e) else {
        return;
    };
    h.vis = if h.flags & entity_flags::DISABLED != 0 {
        Vis::Invis
    } else if Some(h.bone) == holster && h.bone != hand {
        Vis::Holster
    } else {
        Vis::Hand
    };
    h.holster_visible = h.vis == Vis::Holster;
    if h.vis != Vis::Invis {
        world.entity_mut(e).remove::<super::saved::LimitNetworking>();
    }
}
