//! `BasePlayer.OnProjectileAttack`: the client says a fired projectile hit something. The hit
//! becomes a `HitInfo`, passes the record checks and ProjectileHack (`attack_check`), then the
//! record advances, `Projectile.CalculateDamage` fills the damage, integrity drops, and the hit
//! entity's `OnAttacked` (`melee::on_attacked` — W3 owns what follows) and the impact effects run.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_net::{NetError, NetReader};
use rsf_physics::Vec3 as PVec3;
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::PlayerProjectileAttack;

use super::attack_check::{Report, is_water, validate};
use super::fired::{self, Modifier, expired};
use super::math::normalize;
use super::verify::log;
use crate::combat::effects::impact_effect;
use crate::combat::hit::HitInfo;
use crate::combat::projectile::ProjectileHit;
use crate::entity::Networkable;
use crate::entity::player::Player;
use crate::entity::tick_history::magnitude;
use crate::truth::projectile::ProjectileDef;
use crate::truth::{Prefabs, Protections};

/// `antihack.projectile_damagedepth` / `projectile_impactspawndepth`.
const DAMAGE_DEPTH: i32 = 2;

fn v(p: &rsf_proto::generated::unityengine::Vector3) -> PVec3 {
    rsf_physics::v3(p.x, p.y, p.z)
}

/// A validated projectile hit: the `HitInfo` for `OnAttacked`, its projectile and the record's
/// hit count after it.
pub struct ProjectileStrike {
    pub info: HitInfo,
    pub projectile: ProjectileDef,
    pub hits: i32,
}

/// port: BasePlayer.OnProjectileAttack (guard `FromOwner`) — a decode failure kicks; an invalid
/// hit is dropped (`AddViolation(projectile_penalty 0)`); a valid one ends in
/// NpcNoiseManager.OnProjectileHit.
#[crate::probe::hit]
pub fn on_projectile_attack(
    world: &mut World,
    player: Entity,
    args: &[u8],
) -> Result<(), NetError> {
    if let Some(s) = register_hit(world, player, args)? {
        let (at, weapon) = (s.info.hit_position_world, s.info.weapon);
        apply(world, &s.projectile, s.info, s.hits);
        crate::animal::brain::noise::projectile_hit(world, player, at.into(), weapon);
    }
    Ok(())
}

/// OnProjectileAttack up to the hit entity's `OnAttacked`: the checks, the record's advance and
/// the damage — `None` when the hit is refused (the reason logged).
pub fn register_hit(
    world: &mut World,
    player: Entity,
    args: &[u8],
) -> Result<Option<ProjectileStrike>, NetError> {
    let msg: PlayerProjectileAttack = NetReader::new(args).game_proto(Limits::rpc())?;
    let Some(pa) = msg.player_attack.as_deref() else {
        return Ok(None);
    };
    let attack = pa.attack.as_deref().cloned().unwrap_or_default();
    let mut info = HitInfo::load_from_attack(world, &attack);
    info.initiator = Some(player);
    info.source = world.get::<Player>(player).map_or(0, |p| p.userid);
    let id = pa.projectile_id;
    let hit_velocity = v(&msg.hit_velocity);
    if info.is_nan_or_infinity()
        || !hit_velocity.is_finite()
        || !msg.hit_distance.is_finite()
        || !msg.travel_time.is_finite()
    {
        return Ok(refuse("Contains NaN", id));
    }
    let Some(mut p) = fired::get(world, player, id) else {
        return Ok(refuse("Missing ID", id));
    };
    if p.integrity <= 0.0 {
        return Ok(refuse("Integrity is zero", id));
    }
    if expired(world, &p) {
        return Ok(refuse("Lifetime is zero", id));
    }
    if p.ricochets > 0 {
        return Ok(refuse("Projectile attack is ricochet", id));
    }
    if hit_velocity == PVec3::ZERO {
        return Ok(refuse("Projectile hitVelocity is zero", id));
    }
    info.weapon = p.weapon.filter(|&w| world.get_entity(w).is_ok());
    let report = Report {
        travel: msg.travel_time.mono_clamp(p.travel_time, fired::LIFETIME),
        hit_velocity,
        hit_distance: msg.hit_distance,
    };
    let def = p.ammo.projectile.clone();
    let (mut position, mut velocity, mut partial) = (p.position, p.velocity, p.partial_time);
    if p.protection > 0 {
        let (valid, sim) = validate(world, player, &info, &mut p, &report);
        if !valid {
            fired::put(world, player, id, p);
            return Ok(None);
        }
        (position, velocity, partial) = (sim.position, sim.velocity, sim.partial_time);
    }
    info.projectile = Some(Box::new(ProjectileHit {
        id,
        hits: p.hits,
        distance: msg.hit_distance,
        integrity: p.integrity,
        travel_time: msg.travel_time,
        trajectory_mismatch: p.trajectory_mismatch,
        velocity,
        prefab: def.clone(),
        ammo_itemid: p.ammo_itemid,
        category: p.ammo.category.clone(),
    }));
    p.position = info.hit_position_world;
    p.velocity = normalize(velocity) * magnitude(hit_velocity);
    p.travel_time = report.travel;
    p.partial_time = partial;
    p.hits += 1;
    p.last_entity_hit = info.hit_entity;
    p.simulated_positions = vec![position];
    info.damage_properties = def.damage_properties.clone();
    calculate_damage(&def, &mut info, p.modifier, p.integrity);
    p.integrity = integrity_after(world, &def, &info, p.integrity);
    if p.integrity <= 0.0 && def.remain_in_world {
        let pickup = p.pickup_item.take();
        crate::weapons::world_projectile::create(world, &info, p.ammo_itemid, &def, pickup);
    }
    let hits = p.hits;
    let ammo = super::impact::calls_impact(p.integrity, hits).then(|| p.ammo.clone());
    fired::put(world, player, id, p);
    if let Some(ammo) = ammo {
        super::impact::server_projectile_hit(world, &ammo, &info);
    }
    Ok(Some(ProjectileStrike {
        info,
        projectile: def,
        hits,
    }))
}

fn refuse(why: &str, id: i32) -> Option<ProjectileStrike> {
    log("ProjectileHack", &format!("{why} ({id})"));
    None
}

/// The hit entity's `OnAttacked` (within `projectile_damagedepth`), then the impact effects.
fn apply(world: &mut World, def: &ProjectileDef, mut info: HitInfo, hits: i32) {
    if let Some(t) = info.hit_entity {
        if hits <= DAMAGE_DEPTH {
            crate::melee::on_attacked(world, t, &mut info);
        } else {
            tracing::debug!(target: "rsf_server::validate", "projectile past damage depth (ricochet)");
        }
    }
    if !def.use_custom_effect || def.play_default_hit_effects {
        impact_effect(world, &info, None);
    }
    if let (true, Some(fx)) = (def.use_custom_effect, def.client_effect_prefab.as_deref()) {
        crate::combat::effects::run_at(
            world,
            fx,
            info.hit_position_world,
            info.hit_normal_world,
            info.source,
        );
    }
}

/// port: Projectile.CalculateDamage — `damageTypes × scale × (offset + scale × falloff)`, the
/// falloff lerping `damageMultipliers` over `damageDistances` by `ProjectileDistance`.
#[crate::probe::hit]
pub fn calculate_damage(def: &ProjectileDef, info: &mut HitInfo, m: Modifier, scale: f32) {
    let near = m.distance_offset + m.distance_scale * def.damage_distances.0;
    let far_dist = if m.far_distance_scale >= 0.0 {
        m.far_distance_scale
    } else {
        1.0
    };
    let far = m.distance_offset + m.distance_scale * far_dist * def.damage_distances.1;
    let far_mult = if m.far_damage_scale >= 0.0 {
        m.far_damage_scale
    } else {
        def.damage_multipliers.1
    };
    let distance = info.projectile.as_ref().map_or(0.0, |p| p.distance);
    let t = inverse_lerp(near, far, distance);
    let mult = def.damage_multipliers.0 + (far_mult - def.damage_multipliers.0) * t;
    let k = scale * (m.damage_offset + m.damage_scale * mult);
    let scaled: Vec<(usize, f32)> = def.damage_types.iter().map(|&(t, a)| (t, a * k)).collect();
    info.damage_types.add(&scaled);
}

/// `Mathf.InverseLerp`
fn inverse_lerp(a: f32, b: f32, x: f32) -> f32 {
    if a == b {
        0.0
    } else {
        ((x - a) / (b - a)).mono_clamp(0.0, 1.0)
    }
}

/// OnProjectileAttack's integrity rule: water costs `waterIntegrityLoss`; a world hit or a
/// non-penetrating projectile stops; else `PenetrationResistance / penetrationPower` comes off.
fn integrity_after(world: &World, def: &ProjectileDef, info: &HitInfo, integrity: f32) -> f32 {
    if is_water(world, info.hit_material) {
        return if def.water_integrity_loss > 0.0 {
            (integrity - def.water_integrity_loss).mono_clamp(0.0, 1.0)
        } else {
            integrity
        };
    }
    let Some(t) = info.hit_entity.filter(|_| def.penetration_power > 0.0) else {
        return 0.0;
    };
    (integrity - penetration_resistance(world, t) / def.penetration_power).mono_clamp(0.0, 1.0)
}

/// port: BaseEntity.PenetrationResistance — players and entities
/// without `baseProtection` 100, else that protection's density (no vehicles yet).
/// port: BaseCombatEntity.PenetrationResistance
/// port: BasePlayer.PenetrationResistance
#[crate::probe::hit]
fn penetration_resistance(world: &World, e: Entity) -> f32 {
    if world.get::<Player>(e).is_some() {
        return 100.0;
    }
    let prot = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .filter(|p| p.is("BaseCombatEntity"))
        .and_then(|p| {
            p.fields
                .storage
                .as_ref()
                .and_then(|s| s.base_protection.clone())
        });
    prot.and_then(|n| world.resource::<Protections>().density(&n))
        .unwrap_or(100.0)
}
