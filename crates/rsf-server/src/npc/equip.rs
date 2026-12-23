//! `NPCPlayer.EquipTest` (0.25 s after ServerInit) → EquipWeapon: belt slot 0 made active and
//! topped up; a scientist's gun gets a flashlight (1 in 3, lit by night via LightCheck) or a lit
//! lasersight.

use bevy_ecs::prelude::*;

use super::weapon::{add_mod, set_lights_on};
use crate::entity::held::Held;
use crate::entity::inventory::PlayerInventory;
use crate::entity::invoke_handler::invoke_randomized;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::item::Item;
use crate::item::moves::BELT;
use crate::truth::Prefabs;

/// `HumanNPC.lightsOn`.
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct LightsOn(pub bool);

fn entity_of(world: &World, id: u64) -> Option<Entity> {
    (id != 0).then(|| world.resource::<NetIndex>().0.get(&NetId(id)).copied()).flatten()
}

fn is_type(world: &World, e: Entity, t: &str) -> bool {
    world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|p| p.is(t))
}

pub fn belt_slot0(world: &World, npc: Entity) -> Option<Item> {
    world.get::<PlayerInventory>(npc)?.containers.0[BELT].items.iter().find(|i| i.position == 0).cloned()
}

/// port: NPCPlayer.EquipWeapon(Boolean)
/// port: ScientistNPC.EquipWeapon(Boolean)
/// port: ScarecrowNPC.EquipWeapon(Boolean)
/// Every caller is `EquipTest` (skipDeployDelay true).
#[crate::probe::hit]
pub fn equip_weapon(world: &mut World, npc: Entity) {
    let Some(mut item) = belt_slot0(world, npc) else { return };
    crate::entity::inventory::update_active_item(world, npc, item.uid);
    let Some(gun) = entity_of(world, item.held_entity) else { return };
    if is_type(world, gun, "AttackEntity") {
        crate::entity::attack::reset_attack_cooldown(world, gun);
    }
    if let Some(c) = world.get::<crate::guns::magazine::Magazine>(gun).map(|m| m.capacity) {
        crate::guns::magazine::set_ammo_count(world, gun, c);
    }
    crate::weapons::flamethrower::top_up_ammo(world, gun);
    if super::is_scarecrow(world, npc) {
        crate::weapons::chainsaw::server_npc_start(world, gun);
    }
    if !is_type(world, npc, "ScientistNPC") || item.contents.is_none() {
        return;
    }
    let flashlight = crate::rand::range_int(world, "ScientistNPC.EquipWeapon", 0, 3) == 0;
    let added = add_mod(world, &mut item, if flashlight { "weapon.mod.flashlight" } else { "weapon.mod.lasersight" });
    put_back(world, npc, item);
    if flashlight {
        if !added {
            return;
        }
        world.entity_mut(npc).insert(LightsOn(false));
        invoke_randomized(world, npc, "HumanNPC.LightCheck", 0.0, 30.0, 5.0);
        light_check(world, npc);
    } else {
        light_toggle(world, npc);
        world.entity_mut(npc).insert(LightsOn(true));
    }
}

fn put_back(world: &mut World, npc: Entity, item: Item) {
    let Some(mut inv) = world.get_mut::<PlayerInventory>(npc) else { return };
    let belt = &mut inv.containers.0[BELT];
    if let Some(slot) = belt.items.iter_mut().find(|i| i.uid == item.uid) {
        *slot = item;
        belt.dirty = true;
    }
}

/// port: HumanNPC.LightCheck — toggled when night and off, or day and on.
#[crate::probe::hit]
pub fn light_check(world: &mut World, npc: Entity) {
    let on = world.get::<LightsOn>(npc).is_some_and(|l| l.0);
    if crate::metabolism::sun::is_night(world) != on {
        light_toggle(world, npc);
        world.entity_mut(npc).insert(LightsOn(!on));
    }
}

/// port: BasePlayer.LightToggle(bool) — `mask` true: the held entity's lights flipped. TODO: emissive
/// wearables and the mounted seat's toggle.
#[crate::probe::hit]
pub fn light_toggle(world: &mut World, npc: Entity) {
    let Some(inv) = world.get::<PlayerInventory>(npc) else { return };
    let Some(gun) = inv.active().map(|i| i.held_entity).and_then(|id| entity_of(world, id)) else { return };
    let lit = world.get::<Held>(gun).is_some_and(|h| h.flags & crate::base::flags::RESERVED5 != 0);
    set_lights_on(world, gun, !lit);
}
