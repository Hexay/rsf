//! An NPC's death: `BasePlayer.OnDied` → `NPCPlayer.CreateCorpse` (its type's corpse prefab
//! where it stood, `Reserved2` and its sash as `Reserved5`, its inventory taken, all but the
//! clothes cleared — main and belt held entities die there —, `ApplyLoot`), `inventory.Strip`, the dead snapshot, then `KillMessage` on the
//! next frame (its children die with it), lootable 2 s later (`combat::corpse_loot`); a
//! soul-released scarecrow's `bonusLootSlots` on top.

use crate::base::flags::{RESERVED2, RESERVED5};
use bevy_ecs::prelude::*;

use super::wear;
use crate::combat::corpse::PlayerCorpse;
use crate::entity::inventory::PlayerInventory;
use crate::entity::invoke::Invoke;
use crate::entity::network::send_network_update_immediate;
use crate::entity::saved::Restored;
use crate::persist::disk::DiskOnly;
use crate::entity::{NetId, NetIds, NetIndex, Networkable, Transform};
use crate::item::moves::{BELT, MAIN, WEAR};
use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::truth::Prefabs;

const SCIENTIST_CORPSE: &str = "assets/prefabs/npc/scientist/scientist_corpse.prefab";
const MURDERER_CORPSE: &str = "assets/prefabs/npc/murderer/murderer_corpse.prefab";
const FRANKENSTEIN_CORPSE: &str = "assets/rust.ai/agents/NPCPlayer/pet/frankensteinpet_corpse.prefab";
/// `server.npccorpsedespawn` (NPCPlayerCorpse.GetRemovalTime).
pub const NPC_CORPSE_DESPAWN: f32 = 600.0;
/// `NPCPlayer.CreateCorpse`'s `SetLootableIn(2f)`.
const LOOTABLE_IN: f32 = 2.0;
/// `PlayerFlags.DisplaySash`.
const DISPLAY_SASH: i32 = crate::entity::sash::DISPLAY_SASH;
const MAIN_SLOTS: i32 = 24;
const BELT_SLOTS: i32 = 6;

fn is_type(world: &World, prefab: u32, t: &str) -> bool {
    world.resource::<Prefabs>().get(prefab).is_some_and(|p| p.is(t))
}

pub fn is_npc_corpse(world: &World, e: Entity) -> bool {
    world.get::<Networkable>(e).is_some_and(|n| is_type(world, n.prefab_id, "NPCPlayerCorpse"))
}

/// `CorpsePath` and `OverrideCorpseName` by type (`displayName` = its networked name).
/// TODO(exact): Gingerbread's empty containers and Frankenstein's cleared clothes.
fn corpse_of(world: &World, prefab: u32, user_id: u64, name: &str) -> (String, String) {
    if is_type(world, prefab, "ScarecrowNPC") {
        return (MURDERER_CORPSE.into(), "Scarecrow".into());
    }
    if is_type(world, prefab, "GingerbreadNPC") {
        return (gingerbread_corpse(world, prefab, user_id), "Gingerbread".into());
    }
    if is_type(world, prefab, "FrankensteinPet") {
        return (FRANKENSTEIN_CORPSE.into(), "Frankenstein".into());
    }
    let name = if is_type(world, prefab, "NPCShopKeeper") { "Shopkeeper".into() } else { name.to_owned() };
    (SCIENTIST_CORPSE.into(), name)
}

/// port: GingerbreadNPC.get_CorpseResourcePath
#[crate::probe::hit]
fn gingerbread_corpse(world: &World, prefab: u32, user_id: u64) -> String {
    let fields = world.resource::<Prefabs>().get(prefab).map(|p| &p.corpse);
    let path = if crate::world::statics_port::is_female(user_id) { fields.and_then(|c| c.female.clone()) } else { fields.and_then(|c| c.male.clone()) };
    path.unwrap_or_else(|| MURDERER_CORPSE.into())
}

/// port: BasePlayer.OnDied (an NPC) → NPCPlayer.CreateCorpse, Strip, SendNetworkUpdateImmediate,
/// `Invoke(KillMessage, 0)`.
#[crate::probe::hit]
pub fn on_killed(world: &mut World, e: Entity) {
    if let Some(c) = create_corpse(world, e) {
        send_network_update_immediate(world, c);
    }
    crate::vehicle::dismount::dismount_dying_npc(world, e);
    strip(world, e);
    send_network_update_immediate(world, e);
    crate::entity::invoke_lockstep::invoke(world, e, Invoke::Kill(crate::entity::invoke_lockstep::kill::KILL_MESSAGE), 0.0);
}

/// port: NPCPlayer.CreateCorpse — `DropCorpse` at its position and death rotation (no NavAgent
/// offset: the ported types have none), main/wear/belt taken into fresh containers and all but
/// the clothes cleared (`KeepCorpseClothingIntact`), then `ApplyLoot` into main.
#[crate::probe::hit]
fn create_corpse(world: &mut World, e: Entity) -> Option<Entity> {
    let prefab = world.get::<Networkable>(e)?.prefab_id;
    let id = world.get::<Networkable>(e)?.id;
    let tf = *world.get::<Transform>(e)?;
    let bp = world.get::<Restored>(e)?.0.base_player.as_deref().cloned().unwrap_or_default();
    let (path, name) = corpse_of(world, prefab, bp.userid, bp.name.as_deref().unwrap_or_default());
    let Some(corpse_prefab) = world.resource::<Prefabs>().id_of(&path) else {
        tracing::error!("npc {}: no corpse prefab {path}", id.0);
        return None;
    };
    let mut wear_c = {
        let uid = world.resource_mut::<NetIds>().take().0;
        ItemContainer::server_initialize(uid, 8, 0, 2, Accept::Any)
    };
    let main = ItemContainer::server_initialize(world.resource_mut::<NetIds>().take().0, MAIN_SLOTS, 0, 0, Accept::Any);
    let belt = ItemContainer::server_initialize(world.resource_mut::<NetIds>().take().0, BELT_SLOTS, 0, 0, Accept::Any);
    let clothes = wear(world, e);
    if !clothes.is_empty() {
        crate::entity::player_inv_events::on_clothing_changed(world, e);
    }
    for item in clothes {
        crate::loot::move_to(world, &mut wear_c, item);
    }
    let loot = Loot {
        prefab,
        site: if is_type(world, prefab, "ScarecrowNPC") { "ScarecrowNPC.ApplyLoot" } else { crate::loot::HUMAN_SITE },
        soul: world.get::<super::damage::SoulReleased>(e).is_some(),
        loadout: world.get::<super::Npc>(e).and_then(|n| n.loadout.clone()),
    };
    kill_held(world, e, &[MAIN, WEAR, BELT], true);
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let c = crate::entity::spawn::create_prefab(world, corpse_prefab, tf.position, tf.rotation, one)?;
    let sash = bp.player_flags & DISPLAY_SASH != 0;
    world.entity_mut(c).insert(PlayerCorpse { containers: vec![main, wear_c, belt], player_name: name, streamer_name: String::new(), player_steam_id: bp.userid, parent: id });
    crate::lifecycle::server_init(world, c);
    // TODO: settle the corpse on the launch (item_physics); only its draws are taken.
    let _launch = crate::item_physics::velocity::corpse_launch(world);
    crate::combat::corpse::init_dispenser(world, c, None);
    if let Some(mut r) = world.get_mut::<Restored>(c) {
        let b = r.0.base_entity.get_or_insert_with(Default::default);
        b.flags |= RESERVED2 | if sash { RESERVED5 } else { 0 };
    }
    crate::combat::corpse::reset_removal_time(world, c);
    crate::combat::corpse_loot::set_lootable_in(world, c, LOOTABLE_IN);
    kill_held(world, e, &[MAIN, BELT], false);
    if !crate::plugins::combat_hooks::corpse_hooked() {
        apply_loot(world, c, &loot);
    } else if !crate::plugins::combat_hooks::corpse_populate(world, e, c) {
        populate(world, c, &loot);
    }
    Some(c)
}

/// port: ItemModEntity.OnParentChanged (`player_only`: `TakeFrom` hands the item to the corpse,
/// no owner player) — `heldEntity.Kill()`
/// port: ItemModEntity.OnRemove (the corpse's main and belt `Clear`) — `heldEntity.Kill()`
/// In container then list order; ours never moves the items, the NPC's record keeps them.
#[crate::probe::hit]
fn kill_held(world: &mut World, e: Entity, ks: &[usize], player_only: bool) {
    let defs = world.resource::<crate::truth::ItemDefinitions>();
    let only = |i: &crate::item::Item| defs.get(i.itemid).is_some_and(|d| d.player_only_entity) == player_only;
    let ids: Vec<u64> = ks.iter().flat_map(|&k| super::items(world, e, k)).filter(|i| i.held_entity != 0 && only(i)).map(|i| i.held_entity).collect();
    for id in ids {
        if let Some(&h) = world.resource::<NetIndex>().0.get(&NetId(id)) {
            crate::entity::kill::kill(world, h);
        }
    }
}

/// With OnCorpsePopulate subscribed: the clear (all but the clothes) and `ApplyLoot` after the hook,
/// on the spawned corpse. Main and belt hold only a plugin's items here: ours never takes the NPC's.
fn populate(world: &mut World, c: Entity, loot: &Loot) {
    let Some(mut corpse) = world.entity_mut(c).take::<PlayerCorpse>() else { return };
    for k in [0, 2] {
        for item in std::mem::take(&mut corpse.containers[k].items) {
            crate::building::pay::remove_item(world, &item);
        }
    }
    world.entity_mut(c).insert(corpse);
    apply_loot(world, c, loot);
}

/// What `ApplyLoot` reads of the dead NPC.
struct Loot {
    prefab: u32,
    site: &'static str,
    soul: bool,
    loadout: Option<std::sync::Arc<str>>,
}

/// `ApplyLoot` into the spawned corpse's main, after its `ServerInit` draws.
fn apply_loot(world: &mut World, c: Entity, loot: &Loot) {
    let Some(mut corpse) = world.entity_mut(c).take::<PlayerCorpse>() else { return };
    crate::loot::apply_npc_loot(world, loot.prefab, &mut corpse.containers[0], loot.site, loot.soul, loot.loadout.as_deref());
    world.entity_mut(c).insert(corpse);
}

/// An NPC known only by its record gets that record's containers and active item: the saved one's, else (a pin) the
/// network one's, which has no main.
fn ensure_inventory(world: &mut World, e: Entity) {
    if world.get::<PlayerInventory>(e).is_some() {
        return;
    }
    let disk = world.get::<DiskOnly>(e).and_then(|d| d.0.base_player.as_deref()?.inventory.as_deref().cloned());
    let Some(shown) = world.get::<Restored>(e).and_then(|r| r.0.base_player.as_deref()) else { return };
    let active = shown.held_entity.0;
    let Some(mut saved) = disk.or_else(|| shown.inventory.as_deref().cloned()) else { return };
    saved.inv_main.get_or_insert_default();
    if let Some(inv) = crate::persist::rehydrate::inventory(world, &saved) {
        world.entity_mut(e).insert(PlayerInventory { active_item: active, ..inv });
    }
}

/// port: PlayerInventory.Strip — the dead NPC's snapshot and saved record carry empty containers;
/// `svActiveItemID` stays. The clothes' removal queues the deferred update that shows both emptied containers,
/// before `KillMessage`.
#[crate::probe::hit]
fn strip(world: &mut World, e: Entity) {
    ensure_inventory(world, e);
    super::disk_state::strip(world, e);
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(e) {
        for c in &mut inv.containers.0 {
            c.dirty = !c.items.is_empty();
            c.items.clear();
        }
    }
    if let Some(inv) = world.get_mut::<Restored>(e).map(|r| r.into_inner()).and_then(|r| r.0.base_player.as_mut()).and_then(|b| b.inventory.as_mut()) {
        for c in [inv.inv_main.as_mut(), inv.inv_belt.as_mut(), inv.inv_wear.as_mut()].into_iter().flatten() {
            c.contents.clear();
        }
    }
    crate::item::removes::do_removes(world);
}
