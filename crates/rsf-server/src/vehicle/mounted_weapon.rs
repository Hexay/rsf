//! `MountedWeapon` (the PT boat's turrets): the guns `ServerInit` creates half a second in. Only
//! their creation is ported — the items' uids, held entities and contents, in vanilla's order;
//! `AutoTurret.TryAddWeaponToTurret` (parenting the gun to its attach point, networking it) and
//! the turret's aiming and firing are not: the guns stay in Limbo and die with the turret.

use bevy_ecs::prelude::*;

use crate::children::SpawnedBy;
use crate::entity::invoke::{Invoke, schedule};
use crate::entity::{NetId, NetIndex};
use crate::item::Item;
use crate::truth::ItemDefinitions;

/// `ServerInit`'s `Invoke(…, 0.5f)`.
const ATTACH_DELAY: f32 = 0.5;

/// The guns' items (`_attachedEntity`, `_attachedEntity2` hold their held entities).
#[derive(Component, Debug, Clone, Default)]
pub struct MountedGuns(pub Vec<Item>);

fn weapons(world: &World, e: Entity) -> Vec<String> {
    super::prefab(world, e).map(|i| i.fields.base.mounted_weapons.clone()).unwrap_or_default()
}

/// port: MountedWeapon.ServerInit's weapon `Invoke`. A loaded turret in a replayed window had
/// its guns made before the window (`uid_base`): none here.
pub fn server_init(world: &mut World, e: Entity) {
    if weapons(world, e).is_empty() {
        return;
    }
    let window = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.uid_base.is_some());
    if window && world.get::<crate::persist::load::SavedRecord>(e).is_some() {
        return;
    }
    schedule(world, e, Invoke::AttachWeapons, ATTACH_DELAY);
}

/// port: MountedWeapon.UpdateAttachedWeapon for `_weapon` and, with `HasSecondWeapon`,
/// `_weapon2`: `ItemManager.Create(def, 1)` each.
pub fn attach_weapons(world: &mut World, e: Entity) {
    let mut guns = Vec::new();
    for name in weapons(world, e) {
        let Some(itemid) = world.resource::<ItemDefinitions>().by_name(&name).map(|d| d.itemid) else { continue };
        let Some(item) = crate::item_create::create(world, itemid, 1) else { continue };
        if let Some(&held) = world.resource::<NetIndex>().0.get(&NetId(item.held_entity)) {
            world.entity_mut(held).insert(SpawnedBy(e));
        }
        guns.push(item);
    }
    world.entity_mut(e).insert(MountedGuns(guns));
}
