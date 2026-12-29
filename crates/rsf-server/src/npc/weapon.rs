//! NPC guns: Gen2's `NpcShootingComponent` (its own gun, outside any inventory) and the weapon
//! mod rolls it and `ScientistNPC.EquipWeapon` make — the mod's entity rides the gun.

use bevy_ecs::prelude::*;

use crate::base::flags::RESERVED5;
use crate::entity::held::{self, Held};
use crate::entity::{NetId, NetIndex};
use crate::item::Item;
use crate::truth::ItemDefinitions;

/// `NpcShootingComponent.weapon`'s item: a Gen2 NPC's gun, held and parented to its hand.
#[derive(Component, Debug, Clone)]
pub struct NpcWeapon(pub Item);

fn entity_of(world: &World, id: u64) -> Option<Entity> {
    (id != 0).then(|| world.resource::<NetIndex>().0.get(&NetId(id)).copied()).flatten()
}

/// port: ItemManager.CreateByName for an NPC's mod —
/// `ItemModEntity.ParentToParent` puts its entity on the gun, networked; `Item.Remove` when the
/// contents refuse it. No slot checks: the mods NPCs roll always fit an empty gun.
/// port: Item.MoveToContainer (`weapon.contents`)
#[crate::probe::hit]
pub fn add_mod(world: &mut World, weapon: &mut Item, shortname: &str) -> bool {
    let Some(itemid) = world.resource::<ItemDefinitions>().by_name(shortname).map(|d| d.itemid) else { return false };
    let Some(m) = crate::item_create::create(world, itemid, 1) else { return false };
    let held_id = m.held_entity;
    let refused = match weapon.contents.as_mut() {
        Some(c) => c.insert(m).err(),
        None => Some(m),
    };
    if let Some(m) = refused {
        crate::building::pay::remove_item(world, &m);
        return false;
    }
    if let Some(we) = entity_of(world, weapon.held_entity) {
        crate::guns::mods_changed::mods_changed(world, we);
    }
    if let (Some(me), Some(we)) = (entity_of(world, held_id), entity_of(world, weapon.held_entity)) {
        let bone = crate::entity::held_parent::default_bone(world, itemid);
        held::attach_to_entity(world, me, we, bone);
    }
    crate::persist::held_saving::set_mod_parent(world, weapon);
    true
}

/// port: HeldEntity.SetLightsOn — Reserved5; `BaseProjectile`'s override then
/// `UpdateAttachmentsState` (a no-op for a gun without mods).
#[crate::probe::hit]
pub fn set_lights_on(world: &mut World, gun: Entity, on: bool) {
    let Some(mut h) = world.get_mut::<Held>(gun) else { return };
    let f = if on { h.flags | RESERVED5 } else { h.flags & !RESERVED5 };
    // FlagsUpdateScope(SendNetworkUpdate): an unchanged flag sends no update.
    if f != h.flags {
        h.flags = f;
        crate::weapons::instant_camera::on_flash_toggled(world, gun);
        crate::entity::network::send_network_update(world, gun);
    }
    crate::guns::attachments::update_attachments_state(world, gun);
}

/// port: NpcShootingComponent.ServerInitPostNetworkGroupAssign — the gun created, networked, held
/// on the NPC's hand bone, topped up; a gun with contents gets a flashlight (1 in 3) or a lit
/// lasersight; saving follows the NPC's.
#[crate::probe::hit]
pub fn shooting_init(world: &mut World, npc: Entity, shortname: &str) {
    let prefab = world.get::<crate::entity::Networkable>(npc).map_or(0, |n| n.prefab_id);
    let unsaved = world.get::<crate::persist::save_list::Unsaved>(npc).is_some()
        || !crate::persist::save_list::saves_prefab(world.get_resource::<crate::truth::Prefabs>(), prefab);
    let Some(itemid) = world.resource::<ItemDefinitions>().by_name(shortname).map(|d| d.itemid) else { return };
    let Some(mut item) = crate::item_create::create(world, itemid, 1) else { return };
    let Some(gun) = entity_of(world, item.held_entity) else { return };
    let hand = world.get::<Held>(gun).map_or(0, |h| h.bone);
    held::set_held(world, gun, true);
    held::attach_to_entity(world, gun, npc, hand);
    let capacity = world.get::<crate::guns::magazine::Magazine>(gun).map(|m| m.capacity);
    if let Some(c) = capacity {
        crate::guns::magazine::set_ammo_count(world, gun, c);
    }
    if capacity.is_some() && item.contents.is_some() {
        let flashlight = crate::rand::range_int(world, "NpcShootingComponent.ServerInitPostNetworkGroupAssign", 0, 3) == 0;
        let name = if flashlight { "weapon.mod.flashlight" } else { "weapon.mod.lasersight" };
        if add_mod(world, &mut item, name) && !flashlight {
            set_lights_on(world, gun, true);
        }
    }
    if unsaved {
        crate::persist::save_list::disable_saving(world, gun);
        let ids = item.contents.iter().flat_map(|c| c.items.iter().map(|i| i.held_entity));
        let mods: Vec<Entity> = ids.filter_map(|id| entity_of(world, id)).collect();
        for e in mods {
            crate::persist::save_list::disable_saving(world, e);
        }
    }
    world.entity_mut(npc).insert(NpcWeapon(item));
}
