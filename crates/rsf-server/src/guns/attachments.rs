//! A gun's `ProjectileWeaponMod` children (truth `weapon.weapon_mod`): the lights' `On` flag and
//! the sight aim-cone modifiers `GetAimCone` folds in.

use bevy_ecs::prelude::*;

use crate::base::flags::ON;
use crate::entity::held::Held;
use crate::entity::{NetIndex, Networkable};
use crate::truth::Prefabs;
use crate::truth::weapon::ModFields;

/// `gun`'s weapon-mod children, by net id.
fn mods(world: &mut World, gun: Entity) -> Vec<(Entity, ModFields)> {
    let Some(id) = world.get::<Networkable>(gun).map(|n| n.id) else { return Vec::new() };
    crate::entity::held::children_of(world, id)
        .into_iter()
        .filter_map(|e| Some((e, world.resource::<Prefabs>().get(world.get::<Networkable>(e)?.prefab_id)?.fields.weapon.weapon_mod?)))
        .collect()
}

fn flags(world: &World, e: Entity) -> i32 {
    world.get::<Held>(e).map_or(0, |h| h.flags)
}

/// port: BaseProjectile.ShouldLightsBeOn
#[crate::probe::hit]
fn should_lights_be_on(world: &World, gun: Entity) -> bool {
    if !crate::entity::held_port::lights_on(world, gun) {
        return false;
    }
    if crate::entity::held_port::is_deployed(world, gun) {
        return true;
    }
    let parent = world.get::<Held>(gun).and_then(|h| h.owner).and_then(|o| world.resource::<NetIndex>().0.get(&o).copied());
    parent.and_then(|p| world.resource::<Prefabs>().get(world.get::<Networkable>(p)?.prefab_id)).is_some_and(|p| p.is("AutoTurret"))
}

/// port: BaseProjectile.UpdateAttachmentsState
/// Each light mod's `On` follows `ShouldLightsBeOn`; a changed flag sends an update.
#[crate::probe::hit]
pub fn update_attachments_state(world: &mut World, gun: Entity) {
    let on = should_lights_be_on(world, gun);
    for (e, _) in mods(world, gun).into_iter().filter(|m| m.1.is_light) {
        let Some(mut h) = world.get_mut::<Held>(e) else { continue };
        let f = if on { h.flags | ON } else { h.flags & !ON };
        if f != h.flags {
            h.flags = f;
            crate::entity::network::send_network_update(world, e);
        }
    }
}

/// port: ProjectileWeaponMod.MulModValues
/// With `SumModValues`, over `SelectSightAimCone`: `GetAimCone`'s (scale, offset). A mod with
/// `needsOnForEffects` counts only while `On` (`IsValid`).
#[crate::probe::hit]
pub fn sight_aim_cone(world: &mut World, gun: Entity) -> (f32, f32) {
    let (mut scale, mut offset) = (1.0f32, 0.0f32);
    for (e, m) in mods(world, gun) {
        let valid = !m.needs_on_for_effects || flags(world, e) & ON != 0;
        if valid && m.sight_aim_cone.enabled {
            scale *= m.sight_aim_cone.scalar;
            offset += m.sight_aim_cone.offset;
        }
    }
    (scale, offset)
}

/// port: BaseProjectile.IsSilenced — a silencer child that isn't Broken.
#[crate::probe::hit]
pub fn is_silenced(world: &mut World, gun: Entity) -> bool {
    mods(world, gun).into_iter().any(|(e, m)| m.is_silencer && flags(world, e) & crate::base::flags::BROKEN == 0)
}
