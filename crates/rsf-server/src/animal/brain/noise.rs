//! `NpcNoiseManager`'s server call points: shots, throws, melee and projectile hits, explosions,
//! voice. The manager lives with the others (hazards.rs). TODO(exact): BaseMelee.CLEntityThrow's
//! OnWeaponThrown (no throw).

use bevy_ecs::prelude::*;
use rsf_ai::noise::HitWeapon;

use super::hazards::{self, WorldHazards};
use crate::entity::Networkable;
use crate::math::Vec3;
use crate::truth::Prefabs;

fn id_of(world: &World, e: Entity) -> Option<u64> {
    world.get::<Networkable>(e).map(|n| n.id.0)
}

fn is(world: &World, e: Entity, class: &str) -> bool {
    world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|p| p.is(class))
}

/// A weapon as OnProjectileHit / OnWeaponShot test it.
fn hit_weapon(world: &mut World, weapon: Option<Entity>) -> HitWeapon {
    match weapon {
        Some(w) if is(world, w, "BaseProjectile") => {
            HitWeapon::Projectile { bow: is(world, w, "BowWeapon"), silenced: crate::guns::attachments::is_silenced(world, w) }
        }
        Some(w) if is(world, w, "BaseMelee") => HitWeapon::Melee,
        _ => HitWeapon::Other,
    }
}

/// BaseProjectile.CLProject's (after MakeNoise) and BallistaGun.SERVER_OnProjectileFired's (`weapon`
/// null) `NpcNoiseManager.OnWeaponShot(player, weapon)`.
pub fn weapon_shot(world: &mut World, player: Entity, weapon: Option<Entity>) {
    let Some(id) = id_of(world, player) else { return };
    let (bow, silenced) = match hit_weapon(world, weapon) {
        HitWeapon::Projectile { bow, silenced } => (bow, silenced),
        _ => (false, false),
    };
    hazards::with(world, |m, w| m.noise.on_weapon_shot(&mut WorldHazards(w), id, bow, silenced));
}

/// NpcShootingComponent.Update's `NpcNoiseManager.OnNpcWeaponShot(baseEntity, target, aim)`.
pub(crate) fn npc_weapon_shot(world: &mut World, target: u64, aim: [f32; 3]) {
    hazards::with(world, |m, w| m.noise.on_npc_weapon_shot(&mut WorldHazards(w), target, aim));
}

/// BaseMelee.CLEntityThrow's / CLProject's `NpcNoiseManager.OnWeaponThrown(player, this, canAiHearIt)`.
pub fn weapon_thrown(world: &mut World, player: Entity, can_ai_hear_it: bool) {
    let Some(id) = id_of(world, player) else { return };
    hazards::with(world, |m, w| m.noise.on_weapon_thrown(&mut WorldHazards(w), id, can_ai_hear_it));
}

/// BaseMelee.DoAttackShared's `NpcNoiseManager.OnMeleeHit(this, info)` (while the weapon stands).
pub fn melee_hit(world: &mut World, weapon: Entity) {
    let owner = crate::entity::held_port::get_owner_player(world, weapon).and_then(|p| id_of(world, p));
    hazards::with(world, |m, w| m.noise.on_melee_hit(&mut WorldHazards(w), owner));
}

/// BasePlayer.OnProjectileAttack's `NpcNoiseManager.OnProjectileHit(this, hitInfo)`: `at` =
/// `HitPositionWorld`, `weapon` = `hitInfo.Weapon`.
pub fn projectile_hit(world: &mut World, player: Entity, at: Vec3, weapon: Option<Entity>) {
    let Some(id) = id_of(world, player) else { return };
    let kind = hit_weapon(world, weapon);
    hazards::with(world, |m, w| m.noise.on_projectile_hit(&mut WorldHazards(w), id, [at.x, at.y, at.z], kind));
}

/// TimedExplosive.Explode's `NpcNoiseManager.OnExplosion(creatorEntity, this)`: `at` = the
/// explosive's position.
pub fn explosion(world: &mut World, creator: Option<Entity>, at: Vec3) {
    let Some(id) = creator.and_then(|c| id_of(world, c)) else { return };
    hazards::with(world, |m, w| m.noise.on_explosion(&mut WorldHazards(w), id, [at.x, at.y, at.z]));
}

/// ServerProjectile.ProcessHit's `NpcNoiseManager.OnServerProjectileHit(baseEntity, this, hit)`:
/// `projectile` = its net id (ProjectileImpact has killed it by then), `at` = its position after
/// the move to the hit.
pub fn server_projectile_hit(world: &mut World, projectile: u64, at: Vec3) {
    hazards::with(world, |m, w| m.noise.on_server_projectile_hit(&mut WorldHazards(w), projectile, [at.x, at.y, at.z]));
}

/// BasePlayer.OnReceivedVoice's `NpcNoiseManager.OnVoiceChat(this)`, after the relay.
pub fn voice_chat(world: &mut World, player: Entity) {
    let Some(id) = id_of(world, player) else { return };
    hazards::with(world, |m, w| m.noise.on_voice_chat(&mut WorldHazards(w), id));
}
