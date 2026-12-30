//! A gun's `ProjectileWeaponMod` children (truth `weapon.weapon_mod`): the lights' `On` flag and
//! the sight aim-cone modifiers `GetAimCone` folds in.

use bevy_ecs::prelude::*;

use crate::base::flags::ON;
use crate::entity::held::Held;
use crate::entity::{NetIndex, Networkable};
use crate::truth::Prefabs;
use crate::truth::projectile::WeaponFields;
use crate::truth::weapon::{ModFields, Modifier};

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

/// `BasePlayer.LightToggleEntity`'s mod branch: `gun`'s mod `id` flipped; its new `On` and `isLight`.
pub fn toggle_mod(world: &mut World, gun: Entity, id: u64) -> Option<(bool, bool)> {
    let (e, m) = mods(world, gun).into_iter().find(|(e, _)| world.get::<Networkable>(*e).is_some_and(|n| n.id.0 == id))?;
    let mut h = world.get_mut::<Held>(e)?;
    h.flags ^= ON;
    let on = h.flags & ON != 0;
    crate::entity::network::send_network_update(world, e);
    Some((on, m.is_light))
}

/// port: BaseProjectile.AllowsPingUsage — an unbroken sight that can ping.
#[crate::probe::hit]
pub fn allows_ping_usage(world: &mut World, gun: Entity) -> bool {
    mods(world, gun).into_iter().any(|(e, m)| m.allow_pings && flags(world, e) & crate::base::flags::BROKEN == 0)
}

/// port: ProjectileWeaponMod.MulModValues
/// With `SumModValues`, over one selector: (scale, offset). A mod with `needsOnForEffects` counts
/// only while `On` (`IsValid`).
#[crate::probe::hit]
fn mul_and_sum(world: &mut World, gun: Entity, select: impl Fn(&ModFields) -> Modifier) -> (f32, f32) {
    let (mut scale, mut offset) = (1.0f32, 0.0f32);
    for (e, m) in mods(world, gun) {
        let valid = !m.needs_on_for_effects || flags(world, e) & ON != 0;
        let by = select(&m);
        if valid && by.enabled {
            scale *= by.scalar;
            offset += by.offset;
        }
    }
    (scale, offset)
}

/// `GetAimCone`'s (scale, offset): `SelectSightAimCone`.
pub fn sight_aim_cone(world: &mut World, gun: Entity) -> (f32, f32) {
    mul_and_sum(world, gun, |m| m.sight_aim_cone)
}

/// `ProjectileWeaponMod.Mult` of `SelectMagCap`'s scalars.
pub fn magazine_capacity(world: &mut World, gun: Entity) -> f32 {
    mul_and_sum(world, gun, |m| m.magazine_capacity).0
}

/// `ScaleRepeatDelay`'s (scale, offset): `SelectRepeatDelay`.
pub fn repeat_delay(world: &mut World, gun: Entity) -> (f32, f32) {
    mul_and_sum(world, gun, |m| m.repeat_delay)
}

/// port: BaseProjectile.GetProjectileModifier
#[crate::probe::hit]
pub fn projectile_modifier(world: &mut World, gun: Entity, w: &WeaponFields) -> super::fired::Modifier {
    let damage = mul_and_sum(world, gun, |m| m.projectile_damage);
    let distance = mul_and_sum(world, gun, |m| m.projectile_distance);
    let damage_scale = super::compound_bow::get_damage_scale(world, gun, w, false).unwrap_or(w.damage_scale);
    let distance_scale = super::compound_bow::get_distance_scale(world, gun, w, false).unwrap_or(w.distance_scale);
    super::fired::Modifier {
        damage_scale: damage.0 * damage_scale,
        damage_offset: damage.1,
        distance_scale: distance.0 * distance_scale,
        distance_offset: distance.1,
        far_damage_scale: w.far_damage_scale,
        far_distance_scale: w.far_distance_scale,
    }
}

/// `ConditionLossMultiplier` of an attachment's held entity; 1 when it is no `ProjectileWeaponMod`.
pub fn condition_loss_multiplier(world: &World, held: u64) -> f32 {
    let mod_fields = || {
        let e = world.resource::<NetIndex>().0.get(&crate::entity::NetId(held)).copied()?;
        world.resource::<Prefabs>().get(world.get::<Networkable>(e)?.prefab_id)?.fields.weapon.weapon_mod
    };
    mod_fields().map_or(1.0, |m| m.condition_loss_multiplier)
}

/// port: BaseProjectile.IsBurstEligable
#[crate::probe::hit]
pub fn is_burst_eligible(world: &mut World, gun: Entity, w: &WeaponFields) -> bool {
    w.is_burst_weapon || mods(world, gun).into_iter().any(|(_, m)| m.burst_count > 0)
}

/// port: BaseProjectile.IsSilenced — a silencer child that isn't Broken.
#[crate::probe::hit]
pub fn is_silenced(world: &mut World, gun: Entity) -> bool {
    mods(world, gun).into_iter().any(|(e, m)| m.is_silencer && flags(world, e) & crate::base::flags::BROKEN == 0)
}
