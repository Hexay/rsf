//! `MountedWeapon` (the PT boat's turrets): the guns `ServerInit` creates half a second in — the
//! items' uids, held entities and contents in vanilla's order — and `AutoTurret.TryAddWeaponToTurret`
//! networking each gun as the turret's child. The turret's aiming and firing are not ported.

use bevy_ecs::prelude::*;

use crate::base::flags::{RESERVED5, RESERVED8, RESERVED15};
use crate::children::SpawnedBy;
use crate::entity::held::{Held, entity_flags};
use crate::entity::invoke::{Invoke, schedule};
use crate::entity::{NetId, NetIndex, Networkable, NetworkDirty};
use crate::item::Item;
use crate::truth::{ItemDefinitions, StringPool};
use crate::weapons::world_object::Parented;

/// `ServerInit`'s `Invoke(…, 0.5f)`.
const ATTACH_DELAY: f32 = 0.5;

/// The guns' items (`_attachedEntity`, `_attachedEntity2` hold their held entities).
#[derive(Component, Debug, Clone, Default)]
pub struct MountedGuns(pub Vec<Item>);

fn weapons(world: &World, e: Entity) -> Vec<(String, String)> {
    super::prefab(world, e).map(|i| i.fields.base.mounted_weapons.clone()).unwrap_or_default()
}

/// port: MountedWeapon.ServerInit's weapon `Invoke`. A loaded turret in a replayed window had
/// its guns made before the window (`uid_base`): none here.
#[crate::probe::hit]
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
/// `_weapon2`: `ItemManager.Create(def, 1)` and `TryAddWeaponToTurret` each, then the turret's
/// `Reserved15` and network update.
#[crate::probe::hit]
pub fn attach_weapons(world: &mut World, e: Entity) {
    let mut guns = Vec::new();
    for (name, attach) in weapons(world, e) {
        let Some(itemid) = world.resource::<ItemDefinitions>().by_name(&name).map(|d| d.itemid) else { continue };
        let Some(item) = crate::item_create::create(world, itemid, 1) else { continue };
        if let Some(&held) = world.resource::<NetIndex>().0.get(&NetId(item.held_entity)) {
            world.entity_mut(held).insert(SpawnedBy(e));
            add_to_turret(world, held, e, &attach);
        }
        guns.push(item);
    }
    let attached = !guns.is_empty();
    world.entity_mut(e).insert(MountedGuns(guns));
    crate::base::flags::set_local(world, e, RESERVED15, attached);
    world.entity_mut(e).insert(NetworkDirty);
}

/// port: AutoTurret.TryAddWeaponToTurret (+ UpdateAttachedWeapon's zeroed local position): out
/// of Limbo, `Disabled` off, parented to the turret's attach bone, `SetGenericVisible(true)`
/// (Reserved8) and `SetLightsOn(true)` (Reserved5). Gotcha: the twin guns' local rotation
/// (`Inverse(attach.rotation) * LookRotation(…)`) is ~1e-5° off identity in vanilla; ours is identity.
#[crate::probe::hit]
fn add_to_turret(world: &mut World, gun: Entity, turret: Entity, attach: &str) {
    let Some((id, group)) = world.get::<Networkable>(turret).map(|n| (n.id, n.group)) else { return };
    let bone = world.resource::<StringPool>().get(attach);
    let Some(mut h) = world.get_mut::<Held>(gun) else { return };
    h.owner = Some(id);
    h.bone = bone;
    h.flags = (h.flags & !entity_flags::DISABLED) | RESERVED5 | RESERVED8;
    let local = Parented { parent: turret, bone, local_pos: rsf_physics::v3(0.0, 0.0, 0.0), local_rot: rsf_physics::quat(0.0, 0.0, 0.0, 1.0) };
    world.entity_mut(gun).insert(local);
    if let Some(g) = group {
        crate::entity::groups::switch_group(world, gun, g);
    }
    crate::entity::held::set_limit_networking(world, gun, false);
    world.entity_mut(gun).insert(NetworkDirty);
}
