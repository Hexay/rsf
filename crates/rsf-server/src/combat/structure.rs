//! Damage to the non-player combat entities: `BuildingBlock.Hurt` (a block takes damage through
//! its grade's `damageProtecton`), the base `ScaleDamage` (`baseProtection`), and
//! `DecayEntity.OnDied`'s debris. Destroying a block (`Kill(Gib)`) re-checks stability and the
//! building split through the `Links` / `Decay` removal hooks.

use bevy_ecs::prelude::*;

use super::hit::HitInfo;
use super::hurt::{Outcome, base_hurt, combat_fields, die};
use super::state::is_dead;
use crate::building::defs::BuildingDefs;
use rsf_physics::Vec3 as PVec3;

use crate::building::geom::{euler, euler_angles, mul, rot as rot_vec};
use crate::building::{Block, Placed};
use crate::deployable::small::legacy_shelter;
use crate::entity::bounds::rotation_of;
use crate::entity::invoke::Invoke;
use crate::entity::player::Player;
use crate::entity::{Networkable, Transform};
use crate::truth::{Prefabs, Protections};

/// port: BuildingBlock.Hurt → BaseCombatEntity.Hurt for any non-player combat entity. Under
/// `server.pve` a player hitting a block takes the damage instead; a siege gun on its Ballista
/// passes the hit on (`vehicle::ballista::damage::hurt_owner`), as does a player boat's part;
/// a BaseVehicle's goes through `vehicle::vehicle_hurt::hurt`. No tutorials.
#[crate::probe::hit]
pub fn hurt(world: &mut World, e: Entity, info: &mut HitInfo) -> Outcome {
    if let Some(owner) = crate::vehicle::ballista::damage::hurt_owner(world, e) {
        return match hurt(world, owner, info).killed(owner) {
            Some(d) => Outcome::PassedOnDied(d),
            None => Outcome::Alive,
        };
    }
    if let Some(owner) = crate::deployable::elevator::lift::hurt_owner(world, e) {
        let Some(owner) = owner else { return Outcome::Alive };
        return match hurt(world, owner, info).killed(owner) {
            Some(d) => Outcome::PassedOnDied(d),
            None => Outcome::Alive,
        };
    }
    if let Some(hab) = crate::vehicle::balloon_equip::armor_owner(world, e) {
        return crate::vehicle::balloon_equip::armor_hurt(world, e, hab, info);
    }
    if let Some(tower) = crate::vehicle::siege_tower::tower_of(world, e) {
        let died = !is_dead(world, tower) && crate::vehicle::siege_tower::protected_hurt(world, tower, info);
        return if died && die(world, tower) { Outcome::PassedOnDied(tower) } else { Outcome::Alive };
    }
    if let Some(shelter) = legacy_shelter::hurt_owner(world, e) {
        let died = shelter.filter(|&s| legacy_shelter::protected_hurt(world, s, info));
        return died.map_or(Outcome::Alive, Outcome::PassedOnDied);
    }
    if let Some(outcome) = crate::vehicle::player_boat_damage::part_hurt(world, e, info) {
        return outcome;
    }
    if is_dead(world, e) {
        return Outcome::Alive;
    }
    if crate::vehicle::siege_explosive::is(world, e) {
        return crate::vehicle::siege_explosive::hurt(world, e, info);
    }
    let pve = world.resource::<crate::config::ServerConfig>().decay.pve;
    if world.get::<Block>(e).is_some()
        && pve
        && let Some(p) = info.initiator.filter(|&p| world.get::<Player>(p).is_some())
    {
        let at = info.hit_position_world;
        let total = info.damage_types.total();
        let mut hit = HitInfo::new_damage(None, p, super::damage::GENERIC, total, at, at);
        hit.point_start = rsf_physics::Vec3::ZERO;
        super::player::hurt(world, p, &mut hit);
        return Outcome::Alive;
    }
    crate::building::wallpaper::loss::hurt(world, e, info);
    crate::vehicle::balloon_equip::note_balloon_damage(world, e, info);
    let vehicle = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|p| p.is("BaseVehicle"));
    let died = if vehicle {
        crate::vehicle::vehicle_hurt::hurt(world, e, info)
    } else {
        base_hurt(world, e, info, |w, i| scale_damage(w, e, i)) && die(world, e)
    };
    if died {
        return Outcome::Died;
    }
    // SiegeTower.Hurt: a dead door's Hurt returns at once (`is_dead`).
    for d in crate::vehicle::siege_tower::doors(world, e) {
        if !is_dead(world, d) {
            crate::vehicle::siege_tower::protected_hurt(world, d, info);
        }
    }
    legacy_shelter::hurt(world, e, info);
    Outcome::Alive
}

/// `baseProtection`: a block's grade's `damageProtecton` (BuildingBlock.UpdateGrade), else the
/// prefab's.
pub fn base_protection(world: &World, e: Entity) -> Option<String> {
    if let (Some(b), Some(p)) = (world.get::<Block>(e), world.get::<Placed>(e)) {
        let g = p.construction.grade(b.grade, b.skin)?;
        let defs = world.resource::<BuildingDefs>();
        return defs.grade_asset(&g.asset)?.damage_protection.clone();
    }
    combat_fields(world, e)?.base_protection
}

/// port: BaseCombatEntity.ScaleDamage
#[crate::probe::hit]
pub fn scale_damage(world: &mut World, e: Entity, info: &mut HitInfo) {
    if !info.use_protection {
        return;
    }
    if let Some(p) = crate::vehicle::gear_protection::animal(world, e) {
        return super::protection::scale(&p, info);
    }
    let name = base_protection(world, e);
    scale_by(world, name.as_deref(), info);
}

/// ScaleDamage under the protection `name`.
pub fn scale_by(world: &World, name: Option<&str>, info: &mut HitInfo) {
    if info.use_protection
        && let Some(p) = name.and_then(|n| world.resource::<Protections>().get(n)).copied()
    {
        super::protection::scale(&p.0, info);
    }
}

/// `Layers.Terrain` (`SpawnDebris`'s drop-to-terrain cast).
const TERRAIN: i32 = 8_388_608;

/// port: DecayEntity.OnDied — one `SpawnDebris` per `DebrisPositions` entry, else
/// `SpawnDebris(zero, Euler(debrisRotationOffset), false)`.
#[crate::probe::hit]
pub fn spawn_debris(world: &mut World, e: Entity) {
    let Some(f) = combat_fields(world, e) else {
        return;
    };
    let Some(prefab) = f.debris_prefab.and_then(|p| world.resource::<Prefabs>().id_of(&p)) else {
        return;
    };
    if f.debris_positions.is_empty() {
        let [x, y, z] = f.debris_rotation_offset;
        return spawn_one(world, e, prefab, PVec3::ZERO, euler(rsf_physics::v3(x, y, z)), false);
    }
    for d in f.debris_positions {
        let [x, y, z] = d.rotation;
        let [px, py, pz] = d.position;
        spawn_one(world, e, prefab, rsf_physics::v3(px, py, pz), euler(rsf_physics::v3(x, y, z)), d.drop_to_terrain);
    }
}

/// port: DecayEntity.SpawnDebris — dropped onto terrain within 6 m when asked, skipped when a
/// debris entity already sits within 0.1 m; it removes itself after `server.debrisdespawn`
/// (DebrisEntity.ResetRemovalTime). No parent: blocks and deployables here have none.
#[crate::probe::hit]
fn spawn_one(world: &mut World, e: Entity, prefab: u32, local: PVec3, rot: rsf_physics::Quat, drop: bool) {
    let Some(tf) = world.get::<Transform>(e).copied() else {
        return;
    };
    let base = rotation_of(world, e);
    let origin: PVec3 = tf.position.into();
    let mut at = origin + rot_vec(base, local);
    if drop
        && let Some(h) = world.resource::<crate::physics::Physics>().world.raycast(
            at,
            rsf_physics::v3(0.0, -1.0, 0.0),
            6.0,
            &rsf_physics::QueryFilter::mask(TERRAIN),
        )
    {
        at.y = h.point.y;
    }
    let near = world
        .query::<(&Networkable, &Transform)>()
        .iter(world)
        .any(|(n, t)| n.prefab_id == prefab && (PVec3::from(t.position) - at).length() <= 0.1);
    if near {
        return;
    }
    let r = euler_angles(mul(base, rot));
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let rotation = crate::math::Vec3::new(r.x, r.y, r.z);
    let Some(d) = crate::entity::spawn::create_prefab(world, prefab, at.into(), rotation, one) else {
        return;
    };
    // DebrisEntity.ServerInit: ResetRemovalTime comes before base.ServerInit
    let after = crate::populate::pinned::despawn_after(world, d, super::convars::DEBRIS_DESPAWN);
    crate::entity::invoke_lockstep::invoke(world, d, Invoke::Kill(crate::entity::invoke_lockstep::kill::DEBRIS), after);
    crate::lifecycle::server_init(world, d);
    crate::entity::network::send_network_update_immediate(world, d);
}
