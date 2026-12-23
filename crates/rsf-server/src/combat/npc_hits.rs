//! Pinned NPC hits (rsf.pins `npc_hits`): vanilla's scarecrows and scientists
//! have AI the server does not run, so a replay lands their recorded hits on the players at the
//! recording's time (docs/net/replay/HOW-IT-WORKS.md § How it works (Pins)).

use bevy_ecs::prelude::*;
use serde::Deserialize;

use super::hit::HitInfo;
use crate::entity::player::Player;
use crate::gather::pins::SpawnPins;

#[derive(Deserialize, Debug, Clone)]
pub struct NpcHit {
    /// Pins'-clock seconds.
    pub t: f64,
    pub userid: u64,
    pub point_start: [f32; 3],
    pub damage_type: usize,
    /// What the hit took: after vanilla's `ScaleDamage` (the player's protection, its mount's).
    pub damage: f32,
    /// A gun hit's `HitPositionLocal`.
    #[serde(default)]
    pub impact: Option<[f32; 3]>,
    /// A player-type NPC's `displayName (userID)`: the death line's killer.
    #[serde(default)]
    pub killer: Option<String>,
}

/// The pinned NPC whose hit is landing on this player: `OnDied` names it as vanilla's
/// `BasePlayer` initiator ("You died: killed by {killer}").
#[derive(Component, Debug)]
pub struct NpcKiller(pub String);

/// A pinned Bullet hit is `BaseProjectile.ServerUse`'s: `WeaponPrefab` a gun, `HitBone` unset (no
/// headshot), so `EligibleForWounding` wounds.
#[derive(Component, Debug)]
pub struct NpcGunHit;

/// Lands every pinned hit now due (`OnAttacked` without protection: the amount is post-armor).
/// No weapon: `BaseMelee.ServerUse_Strike`'s `HitInfo(owner, target, Slash, …)` has none, so an
/// NPC's lethal Slash kills outright (`EligibleForWounding`), as vanilla's did.
pub fn frame(world: &mut World) {
    let Some(now) = crate::populate::pinned::clock(world) else {
        return;
    };
    let due = match world.get_resource_mut::<SpawnPins>() {
        Some(mut p) => p.combat.take_npc_hits(now),
        None => return,
    };
    for hit in due {
        land(world, &hit);
    }
}

/// `HitInfo.PointEnd` (the flinch's direction): `BaseProjectile.ServerUse`'s `hit.point`, `DamageUtil.RadiusDamage`'s
/// `ClosestPoint(pos)`. `ServerUse_Strike`'s constructor (`HitInfo.Init`) leaves it zero.
/// TODO(exact): a gun hit without `impact` (only the probes show it) keeps zero too.
fn point_end(world: &World, e: Entity, hit: &NpcHit, start: rsf_physics::Vec3) -> Option<rsf_physics::Vec3> {
    match hit.damage_type {
        super::damage::BULLET => hit.impact.map(|[x, y, z]| crate::parent::to_world(world, e, rsf_physics::v3(x, y, z))),
        super::damage::EXPLOSION => Some(crate::entity::bounds::closest_point(world, e, start)),
        _ => None,
    }
}

/// One pinned hit on the player with its userid.
pub fn land(world: &mut World, hit: &NpcHit) {
    if hit.damage_type >= crate::truth::fields::DAMAGE_TYPES {
        return;
    }
    let mut q = world.query::<(Entity, &Player)>();
    let Some(e) = q.iter(world).find(|(_, p)| p.userid == hit.userid).map(|(e, _)| e) else {
        return;
    };
    let [x, y, z] = hit.point_start;
    let at = world.get::<crate::entity::Transform>(e).map_or(rsf_physics::Vec3::ZERO, |t| t.position.into());
    let start = rsf_physics::v3(x, y, z);
    let mut info = HitInfo::new_damage(None, e, hit.damage_type, hit.damage, at, start);
    info.use_protection = false;
    info.scaled = true;
    if let Some(end) = point_end(world, e, hit, start) {
        info.point_end = end;
        info.hit_position_world = end;
    }
    if let Some(k) = hit.killer.clone() {
        world.entity_mut(e).insert(NpcKiller(k));
    }
    if hit.damage_type == super::damage::BULLET {
        world.entity_mut(e).insert(NpcGunHit);
    }
    super::player::on_attacked(world, e, &mut info);
    if let Ok(mut em) = world.get_entity_mut(e) {
        em.remove::<(NpcKiller, NpcGunHit)>();
    }
    if world.get_entity(e).is_ok() && hit.damage_type == super::damage::SLASH {
        strike_impact(world, e, at, start);
    }
}

/// port: BaseMelee.ServerUse_Strike — after the hit's `OnAttacked`, `Effect.server.ImpactEffect`
/// of a bare HitInfo on the victim: material Flesh, no damage types, no weapon, no source.
/// An NPC's strike is always Slash, so a pinned Slash hit is one (animal bites have no effect).
#[crate::probe::hit]
fn strike_impact(world: &mut World, victim: Entity, at: rsf_physics::Vec3, from: rsf_physics::Vec3) {
    let flesh = world.resource::<crate::truth::StringPool>().get("Flesh");
    let info = HitInfo {
        hit_entity: Some(victim),
        hit_position_world: at,
        hit_normal_world: rsf_physics::math::unity::normalized_managed(from - at),
        hit_material: flesh,
        ..Default::default()
    };
    super::effects::impact_effect(world, &info, None);
}
