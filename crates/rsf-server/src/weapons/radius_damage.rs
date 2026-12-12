//! `DamageUtil.RadiusDamage`: every entity on the mask within the radius, falloff from
//! `minradius`, line of sight to the point, then each hit's `OnAttacked` in overlap order.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use rsf_physics::math::unity::normalized_managed as normalized;

use super::explosive::radius::{remove_wallpaper, vis_entities};
use crate::building::Block;
use crate::combat::hit::HitInfo;
use crate::entity::bounds::{center_point, closest_point};
use crate::entity::colliders::owner;
use crate::entity::guards::is_visible_from;
use crate::entity::player::Player;
use crate::entity::Networkable;
use crate::physics::Physics;

/// `extendedLineOfSight`'s `GamePhysics.LineOfSight` mask.
const EXTENDED_LOS_MASK: i32 = 1_218_519_041;

/// `RadiusDamage`'s parameters (`ignoreAI` off).
#[derive(Debug, Clone, Default)]
pub struct RadiusDamage {
    pub attacker: Option<Entity>,
    pub weapon: Option<Entity>,
    pub pos: PVec3,
    pub min_radius: f32,
    pub radius: f32,
    pub damage: Vec<(usize, f32)>,
    /// Players take this instead when it has entries.
    pub player_damage: Vec<(usize, f32)>,
    pub layers: i32,
    pub extended_los: bool,
    pub ignore_attacking_player: bool,
    pub remove_wallpaper: bool,
    /// `useLineOfSight: false`
    pub no_line_of_sight: bool,
    /// `ignoreEntity`, and the source itself when it owns a collider on the mask.
    pub ignore: [Option<Entity>; 2],
}

/// port: DamageUtil.RadiusDamage — TODO the ducked-player head check (collider bounds),
/// `ShouldSingleHitSharedParentEntity`, boat pieces.
#[crate::probe::hit]
pub fn radius_damage(world: &mut World, p: &RadiusDamage) {
    let (pos, min_r, r) = (p.pos, p.min_radius, p.radius);
    let mut hits = Vec::new();
    for t in vis_entities(world, pos, r, p.layers) {
        if p.ignore.contains(&Some(t)) {
            continue;
        }
        let closest = closest_point(world, t, pos);
        let d = crate::entity::tick_history::magnitude(closest - pos);
        let falloff = crate::math::mathf::clamp01(((f64::from(d) - f64::from(min_r)) / (f64::from(r) - f64::from(min_r))) as f32);
        if p.remove_wallpaper && world.get::<Block>(t).is_some() {
            remove_wallpaper(world, t);
        }
        if p.extended_los && !extended_line_of_sight(world, t, pos) {
            continue;
        }
        if !p.no_line_of_sight && !is_visible_from(world, t, pos, f32::INFINITY) {
            continue;
        }
        let player = world.get::<Player>(t).is_some();
        let list = if player && !p.player_damage.is_empty() { &p.player_damage } else { &p.damage };
        let mut h = HitInfo { initiator: p.attacker, weapon: p.weapon, ..Default::default() };
        h.damage_types.add(list);
        h.damage_types.scale_all(1.0 - falloff);
        h.hit_entity = Some(t);
        h.hit_position_world = closest;
        h.hit_normal_world = normalized(pos - closest);
        h.point_start = pos;
        h.point_end = closest;
        hits.push((t, h));
    }
    for (t, mut h) in hits {
        if p.ignore_attacking_player && p.attacker == Some(t) {
            continue;
        }
        if world.get_entity(t).is_ok() {
            crate::melee::on_attacked(world, t, &mut h);
        }
    }
}

/// `IBoatBuildingPiece`'s implementors.
const BOAT_PIECES: [&str; 6] = ["Anchor", "Plank", "Sail", "SmallEngine", "SmallRamp", "SteeringWheel"];

/// port: DamageUtil.ShouldSingleHitSharedParentEntity — a boat block or piece on a PlayerBoat.
#[crate::probe::hit]
pub fn should_single_hit_shared_parent_entity(world: &World, hit: Entity, parent: Option<Entity>) -> bool {
    use crate::deployable::ctx::is;
    let Some(parent) = parent else { return false };
    is(world, parent, "PlayerBoat") && (is(world, hit, "BoatBuildingBlock") || BOAT_PIECES.iter().any(|c| is(world, hit, c)))
}

/// `GamePhysics.LineOfSight(target.CenterPoint(), pos, …, target)`.
fn extended_line_of_sight(world: &World, t: Entity, pos: PVec3) -> bool {
    let me = world.get::<Networkable>(t).map(|n| owner(n.id));
    world
        .resource::<Physics>()
        .game()
        .line_of_sight(center_point(world, t), pos, EXTENDED_LOS_MASK, 0.0, 0.0, me)
}
