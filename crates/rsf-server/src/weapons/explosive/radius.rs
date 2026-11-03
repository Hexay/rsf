//! An explosion's damage: `DamageUtil.RadiusDamage` (every entity on the mask within the
//! radius, falloff from `minExplosionRadius`, line of sight to the blast) and
//! `TimedExplosive.Explode`'s `onlyDamageParent` branch (satchel, C4: the radius spares
//! buildings; the parent takes the full damage, else the closest visible block a falloff share).

use bevy_ecs::prelude::*;
use rsf_physics::QueryFilter;
use rsf_physics::Vec3 as PVec3;
use rsf_physics::math::unity::normalized_managed as normalized;

use super::Explosive;
use crate::building::Block;
use crate::combat::hit::HitInfo;
use crate::combat::hurt::Combat;
use crate::entity::bounds::{center_point, closest_point};
use crate::entity::guards::is_visible_from;
use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex, Transform};
use crate::physics::Physics;
use crate::truth::weapon::ExplosiveFields;
use crate::weapons::world_object::Parented;

/// `TimedExplosive.fullSplashDamage` / `parentOnlySplashDamage`; `Layers.Construction`.
const FULL_SPLASH: i32 = 1_210_222_849;
const PARENT_ONLY_SPLASH: i32 = 166_144;
const CONSTRUCTION: i32 = 2_097_152;
/// `Explode`'s `splashWallpaperThroughWalls` radius around a parent-only blast.
const WALLPAPER_SPLASH: f32 = 3.4;

/// port: Vis.Entities — the entities owning a collider on `mask` within `radius`, once each (by
/// net id: the overlap order is not Unity's).
pub fn vis_entities(world: &World, pos: PVec3, radius: f32, mask: i32) -> Vec<Entity> {
    let phys = world.resource::<Physics>();
    let mut hits = Vec::new();
    phys.world
        .overlap_sphere(pos, radius, &QueryFilter::mask(mask), &mut hits);
    let index = &world.resource::<NetIndex>().0;
    let mut ids: Vec<u64> = hits
        .into_iter()
        .filter_map(|c| phys.world.describe(c).map(|(_, owner)| owner))
        .filter(|&o| o != 0)
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids.into_iter()
        .filter_map(|id| index.get(&NetId(id)).copied())
        .collect()
}

/// `TimedExplosive.GetDamageList(entity)`: players take `playerDamage` when it has entries.
fn damage_list(world: &World, f: &ExplosiveFields, target: Option<Entity>) -> Vec<(usize, f32)> {
    let player = target.is_some_and(|t| world.get::<Player>(t).is_some());
    if player && !f.player_damage.is_empty() {
        f.player_damage.clone()
    } else {
        f.damage_types.clone()
    }
}

/// A HitInfo of the explosion `e` (`Initiator` = its creator, `WeaponPrefab` = its prefab).
fn hit(world: &World, e: Entity, damage: &[(usize, f32)], scale: f32) -> HitInfo {
    let mut h = HitInfo {
        initiator: world.get::<Explosive>(e).and_then(|x| x.creator),
        weapon: Some(e),
        ..Default::default()
    };
    h.damage_types.add(damage);
    h.damage_types.scale_all(scale);
    h
}

/// port: BuildingBlock.RemoveWallpaper(0) and (1) — our blocks never carry wallpaper, so only
/// what each side sends remains: `SendNetworkUpdateImmediate` and `RefreshSkin` to the group.
fn remove_wallpaper(world: &mut World, block: Entity) {
    let name = world.resource::<crate::truth::StringPool>().get("RefreshSkin");
    for _side in 0..2 {
        crate::entity::network::send_network_update_immediate(world, block);
        crate::entity::rpc::rpc_to_group(world, block, name, Vec::new());
    }
}

/// port: DamageUtil.RadiusDamage — `useLineOfSight` on, no AI, the attacker not spared;
/// `removeWallpaper` strips every block in range, seen or not. TODO: the ducked-player head check
/// (collider bounds), boat pieces.
fn radius_damage(world: &mut World, e: Entity, f: &ExplosiveFields, pos: PVec3, mask: i32, ignore: Option<Entity>, wallpaper: bool) {
    let (min_r, r) = (f.min_explosion_radius, f.explosion_radius);
    let mut hits = Vec::new();
    for t in vis_entities(world, pos, r, mask) {
        if Some(t) == ignore || t == e {
            continue;
        }
        let closest = closest_point(world, t, pos);
        let d = crate::entity::tick_history::magnitude(closest - pos);
        let falloff = ((d - min_r) / (r - min_r)).clamp(0.0, 1.0);
        if wallpaper && world.get::<Block>(t).is_some() {
            remove_wallpaper(world, t);
        }
        let seen = is_visible_from(world, t, pos, f32::INFINITY);
        tracing::debug!(
            "radius {pos:?}: {:?} closest {closest:?} d {d:.3} scale {:.3} visible {seen}",
            world.get::<crate::entity::Networkable>(t).map(|n| n.id.0),
            1.0 - falloff
        );
        if !seen {
            continue;
        }
        let mut h = hit(world, e, &damage_list(world, f, Some(t)), 1.0 - falloff);
        h.hit_entity = Some(t);
        h.hit_position_world = closest;
        h.hit_normal_world = normalized(pos - closest);
        h.point_start = pos;
        h.point_end = closest;
        hits.push((t, h));
    }
    for (t, mut h) in hits {
        if world.get_entity(t).is_ok() {
            crate::melee::on_attacked(world, t, &mut h);
        }
    }
}

/// `entity.Hurt(info)` without `OnAttacked`: players through `BasePlayer.Hurt`, the rest
/// through `BuildingBlock/BaseCombatEntity.Hurt` and their death.
fn hurt(world: &mut World, t: Entity, info: &mut HitInfo) {
    if world.get::<Player>(t).is_some() {
        return crate::combat::player::hurt(world, t, info);
    }
    if world.get::<Combat>(t).is_some()
        && let Some(dead) = crate::combat::structure::hurt(world, t, info).killed(t)
    {
        crate::melee::on_died(world, dead, info);
    }
}

fn is_combat(world: &World, e: Entity) -> bool {
    world.get::<Combat>(e).is_some() || world.get::<Player>(e).is_some()
}

/// port: TimedExplosive.Explode's damage — around `ExplosionCenter` (its bounds' centre; no
/// vehicles or ballistas).
pub fn damage(world: &mut World, e: Entity, f: &ExplosiveFields) {
    let center = center_point(world, e);
    let only_parent = world.get::<Explosive>(e).is_some_and(|x| x.only_damage_parent);
    if !only_parent {
        let wallpaper = f.splash_wallpaper_through_walls;
        return radius_damage(world, e, f, center, FULL_SPLASH, None, wallpaper);
    }
    let parent = world
        .get::<Parented>(e)
        .map(|p| p.parent)
        .filter(|&p| world.get_entity(p).is_ok());
    let combat_parent = parent.filter(|&p| is_combat(world, p));
    radius_damage(world, e, f, center, PARENT_ONLY_SPLASH, combat_parent, false);
    if !parent.is_some_and(|p| world.get::<Block>(p).is_some()) {
        closest_block_damage(world, e, f, center);
    }
    if let Some(p) = combat_parent.filter(|&p| world.get_entity(p).is_ok()) {
        let mut h = hit(world, e, &damage_list(world, f, Some(p)), 1.0);
        h.hit_entity = Some(p);
        hurt(world, p, &mut h);
    }
    if f.splash_wallpaper_through_walls {
        for b in vis_entities(world, center, WALLPAPER_SPLASH, CONSTRUCTION) {
            if world.get::<Block>(b).is_some() {
                remove_wallpaper(world, b);
            }
        }
    }
}

/// The closest live, visible building block to the blast takes the falloff share.
fn closest_block_damage(world: &mut World, e: Entity, f: &ExplosiveFields, center: PVec3) {
    let (min_r, r) = (f.min_explosion_radius, f.explosion_radius);
    let mut best: Option<(Entity, f32)> = None;
    for b in vis_entities(world, center, r, CONSTRUCTION) {
        let alive = world
            .get::<Combat>(b)
            .is_some_and(|c| !c.dead && c.health > 0.0);
        if world.get::<Block>(b).is_none() || !alive {
            continue;
        }
        let d = crate::entity::tick_history::magnitude(closest_point(world, b, center) - center);
        if best.is_none_or(|(_, bd)| d < bd) && is_visible_from(world, b, center, r) {
            best = Some((b, d));
        }
    }
    let Some((b, d)) = best else {
        return;
    };
    let scale = 1.0 - ((d - min_r) / (r - min_r)).clamp(0.0, 1.0);
    let mut h = hit(world, e, &damage_list(world, f, Some(b)), scale);
    h.hit_entity = Some(b);
    h.point_start = center;
    h.point_end = world
        .get::<Transform>(b)
        .map_or(center, |t| t.position.into());
    hurt(world, b, &mut h);
}
