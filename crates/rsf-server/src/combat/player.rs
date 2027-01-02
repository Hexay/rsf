//! Damage to players: `BasePlayer.OnAttacked` (armor condition, then the base OnAttacked, then
//! bleeding, `TakeDamageHit`, flinches and the headshot effect), `BasePlayer.Hurt` (immortality,
//! `pending_health`, the base Hurt with `BasePlayer.ScaleDamage`, `DirectionalDamage`) and
//! `BasePlayer.ScaleDamage` (the hit area's armor, else the clothing base protection, then the
//! weapon's `DamageProperties`).

use bevy_ecs::prelude::*;

use super::data::CombatData;
use super::hit::HitInfo;
use super::hurt::{base_hurt, combat_fields, do_hit_notify};
use super::skeleton::{area, bone_area, is_headshot};
use super::state::{DeathBlow, is_dead, state};
use super::{convars, damage, metabolism, protection};
use crate::entity::player::Player;
use crate::entity::rpc::{client_rpc, signal_broadcast};
use crate::entity::{Networkable, rpc};
use crate::net::Outbox;
use crate::truth::StringPool;

/// `BaseEntity.Signal` flinches.
mod signal {
    pub const FLINCH_HEAD: i32 = 5;
    pub const FLINCH_CHEST: i32 = 6;
    pub const FLINCH_STOMACH: i32 = 7;
    pub const FLINCH_REAR_HEAD: i32 = 8;
    pub const FLINCH_REAR_TORSO: i32 = 9;
}

/// port: PlayerEyes.BodyForward — `rotation * forward` (`entity::body_facing`).
#[crate::probe::hit]
pub fn body_forward(world: &World, e: Entity) -> rsf_physics::Vec3 {
    crate::entity::body_facing::rotation(world, e).rotate(rsf_physics::v3(0.0, 0.0, 1.0))
}

const HEADSHOT_FX: &str = "assets/bundled/prefabs/fx/headshot.prefab";

fn owner_rpc(world: &mut World, e: Entity, name: &str, args: Vec<u8>) {
    let (Some(conn), Some(id)) = (
        world.get::<Player>(e).and_then(|p| p.owner),
        world.get::<Networkable>(e).map(|n| n.id),
    ) else {
        return;
    };
    let name = world.resource::<StringPool>().get(name);
    client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name, args);
}

/// port: BasePlayer.OnAttacked — `info` ends scaled as Hurt left it.
#[crate::probe::hit]
pub fn on_attacked(world: &mut World, e: Entity, info: &mut HitInfo) {
    super::safe_zone::spare_victim(world, e, info);
    let a = bone_area(world, info);
    if a != area::NONE {
        protection::wear_on_attacked(world, e, a, info);
        crate::entity::inventory::server_update(world, e);
    }
    if !is_dead(world, e) {
        do_hit_notify(world, e, info);
    }
    hurt(world, e, info);
    if info.damage_types.total() <= 0.0 {
        return;
    }
    let wounded = world
        .get::<Player>(e)
        .is_some_and(|p| p.has(super::wounded::WOUNDED));
    let d = &info.damage_types;
    if !d.has(damage::BLEEDING)
        && d.is_bleed_causing()
        && !wounded
        && !super::wounded::is_immortal_to(world, e, info)
        && !d.has(damage::BEE_STING)
    {
        metabolism::add_bleeding(world, e, info.damage_types.total() * 0.2);
    }
    super::wounded::check_death_condition(world, e, info);
    owner_rpc(world, e, "TakeDamageHit", Vec::new());
    flinch(world, e, info);
}

/// The attacker's `LifeStoryShotHit` (not melee), the flinch signals and the headshot effect
/// (its `source` the attacker).
fn flinch(world: &mut World, e: Entity, info: &HitInfo) {
    crate::entity::player_life::attacker_shot_hit(world, info);
    let bone = world
        .resource::<StringPool>()
        .name(info.hit_bone)
        .to_owned();
    let rear =
        rsf_physics::vanilla::dot_managed(info.attack_normal(), body_forward(world, e)) > 0.4;
    let attacker_id = info
        .initiator
        .and_then(|a| world.get::<Player>(a))
        .map_or(0, |p| p.userid);
    let s = if is_headshot(world, info) {
        crate::combat::effects::run_on(
            world,
            HEADSHOT_FX,
            e,
            0,
            rsf_physics::v3(0.0, 2.0, 0.0),
            rsf_physics::Vec3::ZERO,
            attacker_id,
            0,
        );
        if let Some(a) = info.initiator.filter(|&a| world.get::<Player>(a).is_some()) {
            crate::entity::life_story::add_life_stat(world, a, "headshot", 1);
        }
        if rear {
            signal::FLINCH_REAR_HEAD
        } else {
            signal::FLINCH_HEAD
        }
    } else if rear {
        signal::FLINCH_REAR_TORSO
    } else if bone == "spine" || bone == "spine2" {
        signal::FLINCH_STOMACH
    } else {
        signal::FLINCH_CHEST
    };
    signal_broadcast(world, e, s, "", 0);
}

/// `halloween.scarecrow_beancan_vs_player_dmg_modifier`: a Murderer-family NPC's explosion.
const SCARECROW_BEANCAN_VS_PLAYER: f32 = 0.1;

/// port: BasePlayer.Hurt — `Died` handling is `BasePlayer.Die` (wounding). No PvE,
/// water guns, bee stings, modifiers, restraints or spectators.
#[crate::probe::hit]
pub fn hurt(world: &mut World, e: Entity, info: &mut HitInfo) {
    if crate::plugins::hooks::take_damage(world, e, info) {
        return;
    }
    let total = info.damage_types.total();
    if is_dead(world, e) || (super::wounded::is_immortal_to(world, e, info) && total >= 0.0) {
        return;
    }
    info.damage_types.scale(damage::FUN_WATER, 0.0);
    metabolism::subtract_pending_health(world, e, info.damage_types.total() * 10.0);
    if super::safe_zone::refuse_attacker(world, e, info) {
        return;
    }
    if info.damage_types.has(damage::EXPLOSION) && info.initiator.is_some_and(|i| crate::npc::is_scarecrow(world, i)) {
        info.damage_types.scale_all(SCARECROW_BEANCAN_VS_PLAYER);
    }
    let died = base_hurt(world, e, info, |w, i| scale_damage(w, e, i));
    tracing::debug!(
        target: "rsf_server::validate",
        "player hurt: {} type {} health {} [player {}]",
        info.damage_types.total(),
        info.damage_types.majority(),
        world.get::<crate::entity::player::Player>(e).map_or(0.0, |p| p.health),
        world.get::<crate::entity::Networkable>(e).map_or(0, |n| n.id.0)
    );
    if died {
        super::wounded::die(world, e, Some(info));
    }
    metabolism::send_changes(world, e);
    let total = info.damage_types.total();
    if info.point_start != rsf_physics::Vec3::ZERO && total >= 0.0 {
        let mut args = rpc::vector_arg(crate::math::Vec3::new(
            info.point_start.x,
            info.point_start.y,
            info.point_start.z,
        ));
        args.extend((info.damage_types.majority() as i32).to_le_bytes());
        args.extend(crate::math::mathf::ceil_to_int(total).to_le_bytes());
        owner_rpc(world, e, "DirectionalDamage", args);
    }
    let blow = DeathBlow::from(world, Some(info));
    state(world, e).cached_non_suicide_hit = blow;
}

/// port: BasePlayer.ScaleDamage — no NPC protection. `info.damageProperties` is the melee
/// weapon's (`BaseMelee.damageProperties`, set by PlayerAttack).
#[crate::probe::hit]
pub fn scale_damage(world: &mut World, e: Entity, info: &mut HitInfo) {
    if info.scaled {
        return;
    }
    crate::vehicle::scale_damage_for_player(world, e, info);
    if info.use_protection {
        let a = bone_area(world, info);
        let p = if a != area::NONE {
            protection::area_protection(world, e, a)
        } else {
            protection::base_protection(world, e)
        };
        protection::scale(&p, info);
    }
    let props = info.damage_properties.clone().or_else(|| {
        info.weapon
            .and_then(|w| combat_fields(world, w))
            .and_then(|f| f.damage_properties)
    });
    if let Some(props) = props {
        let a = bone_area(world, info);
        if a != area::NONE && a != 0 {
            let m = world
                .get_resource::<CombatData>()
                .map_or(1.0, |c| c.multiplier(&props, a));
            info.damage_types.scale_all(m);
        }
    }
    if info
        .initiator
        .is_some_and(|i| world.get::<Player>(i).is_some())
    {
        info.damage_types
            .scale(damage::BULLET, convars::PVP_BULLET_DAMAGE);
    }
}
