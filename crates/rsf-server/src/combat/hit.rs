//! `HitInfo`: one attack as the server evaluates it.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use rsf_physics::math::unity::normalized_managed as normalized;
use rsf_physics::vanilla::dot_managed;
use rsf_proto::generated::protobuf::Attack;

use super::DamageTypes;
use crate::entity::{NetId, NetIndex};

#[derive(Debug, Clone)]
pub struct HitInfo {
    /// The attacking player.
    pub initiator: Option<Entity>,
    /// The weapon's held entity (`Weapon` / `WeaponPrefab`).
    pub weapon: Option<Entity>,
    pub do_hit_effects: bool,
    pub do_decals: bool,
    pub use_protection: bool,
    /// `Predicted.userid`: the attacker's connection, as Effect `source` carries it (0: none).
    pub source: u64,
    pub did_hit: bool,
    pub hit_entity: Option<Entity>,
    pub hit_bone: u32,
    pub hit_part: u32,
    pub hit_material: u32,
    pub hit_position_world: PVec3,
    pub hit_position_local: PVec3,
    pub hit_normal_world: PVec3,
    pub hit_normal_local: PVec3,
    pub point_start: PVec3,
    pub point_end: PVec3,
    pub damage_types: DamageTypes,
    pub can_gather: bool,
    pub did_gather: bool,
    pub gather_scale: f32,
    /// A validated projectile hit's fields (`IsProjectile()`); `None` for melee.
    pub projectile: Option<Box<super::projectile::ProjectileHit>>,
    /// `damageProperties` when not the weapon prefab's (a projectile's: `Projectile.damageProperties`).
    pub damage_properties: Option<String>,
    /// A pinned hit's amount is vanilla's after `ScaleDamage`: ours skips it.
    pub scaled: bool,
}

impl Default for HitInfo {
    fn default() -> Self {
        Self {
            initiator: None,
            weapon: None,
            do_hit_effects: true,
            do_decals: true,
            use_protection: true,
            scaled: false,
            source: 0,
            did_hit: false,
            hit_entity: None,
            hit_bone: 0,
            hit_part: 0,
            hit_material: 0,
            hit_position_world: PVec3::ZERO,
            hit_position_local: PVec3::ZERO,
            hit_normal_world: PVec3::ZERO,
            hit_normal_local: PVec3::ZERO,
            point_start: PVec3::ZERO,
            point_end: PVec3::ZERO,
            damage_types: DamageTypes::default(),
            can_gather: false,
            did_gather: false,
            gather_scale: 1.0,
            projectile: None,
            damage_properties: None,
        }
    }
}

fn v(p: &rsf_proto::generated::unityengine::Vector3) -> PVec3 {
    rsf_physics::v3(p.x, p.y, p.z)
}

impl HitInfo {
    /// port: HitInfo.LoadFromAttack(Attack,bool) (server side). Parented attacks (src/dst
    /// parent ids) are not transformed: nothing in M2 parents a player or a gather target.
    #[crate::probe::hit]
    pub fn load_from_attack(world: &World, attack: &Attack) -> Self {
        let mut h = HitInfo {
            point_start: v(&attack.point_start),
            point_end: v(&attack.point_end),
            ..Default::default()
        };
        if attack.hit_id.0 != 0 {
            h.hit_entity = world
                .resource::<NetIndex>()
                .0
                .get(&NetId(attack.hit_id.0))
                .copied();
            if h.hit_entity.is_some() {
                h.hit_bone = attack.hit_bone;
                h.hit_part = attack.hit_part_id;
            }
        }
        h.did_hit = true;
        h.hit_position_local = v(&attack.hit_position_local);
        h.hit_position_world = v(&attack.hit_position_world);
        h.hit_normal_local = normalized(v(&attack.hit_normal_local));
        h.hit_normal_world = normalized(v(&attack.hit_normal_world));
        h.hit_material = attack.hit_material_id;
        h
    }

    /// port: HitInfo.Init(BaseEntity,BaseEntity,DamageType,float,Vector3)
    #[crate::probe::hit]
    pub fn new_damage(
        initiator: Option<Entity>,
        target: Entity,
        damage_type: usize,
        amount: f32,
        at: PVec3,
        point_start: PVec3,
    ) -> Self {
        let mut h = HitInfo {
            initiator,
            hit_entity: Some(target),
            hit_position_world: at,
            point_start,
            ..Default::default()
        };
        h.damage_types.0[damage_type] += amount;
        h
    }

    /// Vanilla's `HitInfo.Weapon` for a non-melee hit: only a projectile hit sets it
    /// (`firedProjectile.weaponSource`); FlameThrower's and explosives' RadiusDamage leave it null.
    pub fn projectile_weapon(&self) -> Option<Entity> {
        self.projectile.as_ref().and(self.weapon)
    }

    /// port: HitInfo.attackNormal
    #[crate::probe::hit]
    pub fn attack_normal(&self) -> PVec3 {
        normalized(self.point_end - self.point_start)
    }

    /// port: HitInfo.PositionOnRay — a melee hit has no projectile: `Ray.ClosestPoint`. `new Ray`
    /// normalises the already-normalised `attackNormal` again; p3→p4 in melee LOS is rounding-sized,
    /// so its direction (and a mesh hit) hangs on those bits.
    #[crate::probe::hit]
    pub fn position_on_ray(&self, p: PVec3) -> PVec3 {
        let dir = normalized(self.attack_normal());
        self.point_start + dir * dot_managed(p - self.point_start, dir)
    }

    /// port: HitInfo.IsNaNOrInfinity — the vectors a melee hit carries.
    #[crate::probe::hit]
    pub fn is_nan_or_infinity(&self) -> bool {
        [
            self.point_start,
            self.point_end,
            self.hit_position_world,
            self.hit_position_local,
            self.hit_normal_world,
            self.hit_normal_local,
        ]
        .iter()
        .any(|p| !p.is_finite())
    }
}

/// `rsf.hit <tag> <attacker> <amount> <DamageType> [bone] [gather]` (tools/tap ScenarioHit.cs):
/// `OnAttacked` with `HitInfo(attacker, target, type, amount, target position)` and that hit bone;
/// `gather` (in the bone's place or after it) sets `CanGather`.
pub fn scenario_hit(world: &mut World, target: Option<Entity>, attacker: Option<Entity>, amount: f32, ty: &str, bone: &str, gather: bool) -> String {
    let (Some(e), Some(t)) = (target, crate::truth::fields::damage_type(ty)) else { return "rsf.hit: no target or type".into() };
    let at = crate::entity::bounds::position(world, e).unwrap_or_default();
    let start = attacker.and_then(|a| crate::entity::bounds::position(world, a)).unwrap_or_default();
    let mut info = HitInfo::new_damage(attacker, e, t, amount, at, start);
    info.can_gather = gather || bone == "gather";
    if !bone.is_empty() && bone != "gather" {
        info.hit_bone = world.resource::<crate::truth::StringPool>().get(bone);
    }
    crate::melee::on_attacked(world, e, &mut info);
    format!("rsf.hit {} -> {}", world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.id.0), info.hit_bone)
}
