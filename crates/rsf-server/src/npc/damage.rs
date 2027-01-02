//! Damage to NPCs: `BasePlayer.OnAttacked` / `Hurt` / `ScaleDamage` as an NPC takes them (its
//! worn items' area protection, else its prefab's `baseProtection`; the weapon's damage
//! properties), the type's own `Hurt` scaling (`ScarecrowNPC`, `HumanNPC`), the flinches, and
//! death (`corpse`). An NPC has no wounding or connection: no `TakeDamageHit`, it dies
//! outright; its bleeding goes on its saved metabolism (`disk_state`).

use bevy_ecs::prelude::*;

use crate::combat::data::CombatData;
use crate::combat::hit::HitInfo;
use crate::combat::hurt::{Combat, base_hurt, combat_fields, die, do_hit_notify};
use crate::combat::skeleton::{area, bone_area, is_headshot};
use crate::combat::{damage, protection, safe_zone};
use crate::entity::player::Player;
use crate::entity::rpc::signal_broadcast;
use crate::entity::Networkable;
use crate::truth::Prefabs;

/// `halloween.scarecrow_body_dmg_modifier`.
const SCARECROW_BODY_DAMAGE: f32 = 0.25;
/// `server.pveBulletDamageMultiplier`.
const PVE_BULLET_DAMAGE: f32 = 1.0;
const HEADSHOT_FX: &str = "assets/bundled/prefabs/fx/headshot.prefab";
const SOUL_RELEASE_FX: &str = "assets/prefabs/clothes/halloween.scarecrow/effects/soul_release_effect.prefab";

/// `ScarecrowNPC.wasSoulReleased`.
#[derive(Component, Debug, Clone, Copy)]
pub struct SoulReleased;

mod signal {
    pub const FLINCH_HEAD: i32 = 5;
    pub const FLINCH_CHEST: i32 = 6;
    pub const FLINCH_STOMACH: i32 = 7;
    pub const FLINCH_REAR_HEAD: i32 = 8;
    pub const FLINCH_REAR_TORSO: i32 = 9;
}

fn is_type(world: &World, e: Entity, t: &str) -> bool {
    world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is(t))
}

fn dead(world: &World, e: Entity) -> bool {
    world.get::<Combat>(e).is_none_or(|c| c.dead)
}

/// port: BasePlayer.OnAttacked (an NPC) — the safe zone, no worn-item condition (its items are
/// the recording's snapshot), `DoHitNotify`, `Hurt`, then the flinch and headshot effect.
#[crate::probe::hit]
pub fn on_attacked(world: &mut World, e: Entity, info: &mut HitInfo) {
    safe_zone::spare_victim(world, e, info);
    if !dead(world, e) {
        do_hit_notify(world, e, info);
    }
    hurt(world, e, info);
    if world.get_entity(e).is_ok() {
        super::disk_state::add_bleeding(world, e, info);
    }
    if info.damage_types.total() > 0.0 {
        crate::entity::player_life::attacker_shot_hit(world, info);
    }
    // A killed NPC still flinches: `Invoke(KillMessage, 0)` destroys it only later.
    if info.damage_types.total() <= 0.0 || world.get_entity(e).is_err() {
        return;
    }
    flinch(world, e, info);
}

/// The type's `Hurt`, then `BasePlayer.Hurt`: the base Hurt with `ScaleDamage`, `Die` at 0.
pub fn hurt(world: &mut World, e: Entity, info: &mut HitInfo) {
    if dead(world, e) {
        return;
    }
    if is_type(world, e, "ScarecrowNPC") {
        scarecrow_hurt(world, e, info);
    }
    info.damage_types.scale(damage::FUN_WATER, 0.0);
    let refused = safe_zone::refuse_attacker(world, e, info);
    if !refused && base_hurt(world, e, info, |w, i| scale_damage(w, e, i)) && die(world, e) {
        let net = |x: Option<Entity>| x.and_then(|x| world.get::<Networkable>(x)).map_or(0, |n| n.id.0);
        let (npc, by, with) = (net(Some(e)), net(info.initiator), net(info.weapon));
        tracing::debug!(target: "rsf_server::validate", "npc died: type {} initiator {by} weapon {with} [npc {npc}]", info.damage_types.majority());
        killer_stats(world, e, info);
        super::corpse::on_killed(world, e);
    } else if is_type(world, e, "HumanNPC") {
        super::brain::on_hurt(world, e, info.initiator);
    }
}

/// The killer's part of the NPC's death: BasePlayer.OnDied's `kill_player` stat and
/// `LifeStoryKill` (a player initiator other than the NPC), then ScientistNPC.OnDied's
/// `deathStatName` to a non-NPC initiating player.
fn killer_stats(world: &mut World, e: Entity, info: &HitInfo) {
    let Some(k) = info.initiator.filter(|&a| a != e && world.get::<crate::entity::player::Player>(a).is_some()) else { return };
    crate::entity::life_story::add_life_stat(world, k, "kill_player", 1);
    crate::entity::player_life::life_story_kill(world, k, e);
    let prefabs = world.resource::<crate::truth::Prefabs>();
    let stat = world.get::<Networkable>(e).and_then(|n| prefabs.get(n.prefab_id)?.fields.npc.scientist.as_ref().map(|s| s.death_stat_name.clone()));
    if let Some(stat) = stat.filter(|_| !super::is(world, k)) {
        crate::entity::life_story::add_life_stat(world, k, &stat, 1);
    }
}

fn weapon_named(world: &World, info: &HitInfo, part: &str) -> bool {
    info.weapon
        .and_then(|w| world.get::<Networkable>(w))
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.path.to_ascii_lowercase().contains(part))
}

/// port: ScarecrowNPC.Hurt — a vampire stake (Slash + Stab + a trace of Generic) releases the soul
/// (×1000 and its effect); any other non-headshot hit is scaled (a player's or an NPC's by
/// `scarecrow_body_dmg_modifier`, the rest ×2).
#[crate::probe::hit]
fn scarecrow_hurt(world: &mut World, e: Entity, info: &mut HitInfo) {
    let d = &info.damage_types;
    let mut stake = d.has(damage::SLASH) && d.has(damage::STAB) && d.has(damage::GENERIC) && d.get(damage::GENERIC) <= 0.1;
    if stake && (info.projectile.is_some() || (info.weapon.is_some() && !weapon_named(world, info, "vamp"))) {
        stake = false;
    }
    if stake {
        world.entity_mut(e).insert(SoulReleased);
        info.damage_types.scale_all(1000.0);
        let spine3 = world.resource::<crate::truth::StringPool>().get("spine3");
        let fwd = rsf_physics::v3(0.0, 0.0, 1.0);
        crate::combat::effects::run_on(world, SOUL_RELEASE_FX, e, spine3, rsf_physics::Vec3::ZERO, fwd, 0, 0);
    } else if !is_headshot(world, info) {
        let by_player = info.initiator.is_some_and(|i| world.get::<Player>(i).is_some());
        let by_npc = !by_player && info.initiator.is_some_and(|i| super::is(world, i));
        let f = if by_player || by_npc { SCARECROW_BODY_DAMAGE } else { 2.0 };
        info.damage_types.scale_all(f);
    }
}

/// port: BasePlayer.ScaleDamage (an NPC: not mounted, no `UseProtectionForNPCs` hits) — the hit
/// area's worn protection, else `baseProtection`; the weapon's `DamageProperties`; a player's
/// bullets on an NPC × `pveBulletDamageMultiplier`.
#[crate::probe::hit]
fn scale_damage(world: &mut World, e: Entity, info: &mut HitInfo) {
    let a = bone_area(world, info);
    if info.use_protection {
        if a != area::NONE {
            let p = protection::area_protection(world, e, a);
            protection::scale(&p, info);
        } else {
            // a BasePlayer's baseProtection is its clothing's (PreInitShared drops the prefab's)
            protection::scale(&protection::base_protection(world, e), info);
        }
    }
    let props = info
        .damage_properties
        .clone()
        .or_else(|| info.weapon.and_then(|w| combat_fields(world, w)).and_then(|f| f.damage_properties));
    if let Some(props) = props
        && a != area::NONE
        && a != 0
    {
        let m = world.get_resource::<CombatData>().map_or(1.0, |c| c.multiplier(&props, a));
        info.damage_types.scale_all(m);
    }
    if info.initiator.is_some_and(|i| world.get::<Player>(i).is_some()) {
        info.damage_types.scale(damage::BULLET, PVE_BULLET_DAMAGE);
    }
}

/// `BasePlayer.OnAttacked`'s flinch signal and headshot effect (no `LifeStoryShotHit`).
fn flinch(world: &mut World, e: Entity, info: &HitInfo) {
    let rear = rsf_physics::vanilla::dot_managed(info.attack_normal(), crate::combat::player::body_forward(world, e)) > 0.4;
    let attacker = info.initiator.and_then(|a| world.get::<Player>(a)).map_or(0, |p| p.userid);
    let bone = world.resource::<crate::truth::StringPool>().name(info.hit_bone).to_owned();
    let s = if is_headshot(world, info) {
        let up = rsf_physics::v3(0.0, 2.0, 0.0);
        crate::combat::effects::run_on(world, HEADSHOT_FX, e, 0, up, rsf_physics::Vec3::ZERO, attacker, 0);
        if rear { signal::FLINCH_REAR_HEAD } else { signal::FLINCH_HEAD }
    } else if rear {
        signal::FLINCH_REAR_TORSO
    } else if bone == "spine" || bone == "spine2" {
        signal::FLINCH_STOMACH
    } else {
        signal::FLINCH_CHEST
    };
    signal_broadcast(world, e, s, "", 0);
}
