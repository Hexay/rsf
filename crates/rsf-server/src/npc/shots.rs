//! Shots the recording's NPCs fired (rsf.pins `npc_shots`, read off vanilla's probes): the AI's
//! `BaseProjectile.ServerUse` — origin, aimed velocity, seed and damage scale are vanilla's; the
//! trace, the hits and the client-side effect are ours. A hit on a player is only its impact
//! effect here: its damage is pinned (`combat::npc_hits`).

use bevy_ecs::prelude::*;
use rsf_physics::math::unity::normalized_managed as normalized;
use rsf_physics::v3;
use serde::Deserialize;

use crate::clocks::sentry::scan::{blocks_projectiles, trace_all};
use crate::combat::hit::HitInfo;
use crate::entity::guards::visible_from;
use crate::entity::player::Player;
use crate::entity::{NetId, NetIndex};
use crate::gather::pins::SpawnPins;
use crate::guns::fired::Modifier;
use crate::guns::magazine::{Magazine, ammo_def, weapon_fields};
use crate::truth::ItemDefinitions;
use crate::truth::projectile::AmmoDef;

/// `ServerUse`'s `GamePhysics.TraceAll` mask and length.
const MASK: i32 = 1_220_225_793;
const RANGE: f32 = 300.0;
/// A mounted owner's effect starts `vector3 × 6` ahead of its eyes.
const MOUNTED_OFFSET: f32 = 6.0;

#[derive(Deserialize, Debug, Clone)]
pub struct NpcShot {
    /// Pins'-clock seconds.
    pub t: f64,
    /// The gun's (held entity's) net id.
    pub gun: u64,
    pub prefab: String,
    /// The owner's eyes (plus `vector3 × 6` when mounted).
    pub pos: [f32; 3],
    pub velocity: [f32; 3],
    pub seed: i32,
    pub distance: f32,
    /// `GetDamageScale × damageModifier × npcDamageScale`; `None`: no hit of the gun was probed.
    #[serde(default)]
    pub scale: Option<f32>,
    /// The trace's origin, when vanilla's probes saw a hit's `IsVisible`.
    #[serde(default)]
    pub eyes: Option<[f32; 3]>,
    #[serde(default)]
    pub mounted: Option<bool>,
}

pub fn frame(world: &mut World) {
    let Some(now) = crate::populate::pinned::clock(world) else {
        return;
    };
    let due = match world.get_resource_mut::<SpawnPins>() {
        Some(mut p) => p.combat.take_npc_shots(now),
        None => return,
    };
    for s in due {
        fire(world, &s);
    }
}

fn magazine_ammo(world: &World, gun: Entity) -> Option<AmmoDef> {
    let id = match world.get::<Magazine>(gun) {
        Some(m) => m.ammo_type,
        None => world.resource::<ItemDefinitions>().by_name(weapon_fields(world, gun)?.magazine.ammo_type.as_deref()?)?.itemid,
    };
    ammo_def(world, id)
}

/// port: BaseProjectile.ServerUse (an NPC owner, one projectile) — not ported: shields,
/// `ColliderInfo.Shootable`, the hit delayed past 0.2 s of flight (an NPC's targets are near).
fn fire(world: &mut World, s: &NpcShot) {
    let Some(&gun) = world.resource::<NetIndex>().0.get(&NetId(s.gun)) else { return };
    let Some(owner) = crate::children::parent_of(world, gun).filter(|&o| super::is(world, o)) else { return };
    let from = v3(s.pos[0], s.pos[1], s.pos[2]);
    let velocity = v3(s.velocity[0], s.velocity[1], s.velocity[2]);
    if let (Some(scale), Some(ammo), Some(fields)) = (s.scale.filter(|&k| k != 0.0), magazine_ammo(world, gun), weapon_fields(world, gun)) {
        let dir = normalized(velocity);
        let from = match (s.eyes, s.mounted) {
            (Some([x, y, z]), _) => v3(x, y, z),
            (None, Some(true)) => from - dir * MOUNTED_OFFSET,
            _ => from,
        };
        for (h, ent) in trace_all(world, from, dir, RANGE, MASK) {
            let Some(x) = ent.filter(|&x| x != gun && x != owner && world.get_entity(x).is_ok()) else { continue };
            if ignored(world, x) || !visible_from(world, x, from, h.point, RANGE) {
                continue;
            }
            let mut info = HitInfo {
                initiator: Some(owner),
                weapon: Some(gun),
                do_hit_effects: ammo.projectile.do_hit_effects,
                did_hit: true,
                point_start: from,
                point_end: h.point,
                hit_position_world: h.point,
                hit_normal_world: h.normal,
                hit_entity: Some(x),
                ..Default::default()
            };
            crate::guns::attack::calculate_damage(&ammo.projectile, &mut info, Modifier::of(&fields), 1.0);
            info.damage_types.scale_all(scale);
            process_hit(world, x, &ammo, info);
            if blocks_projectiles(world, Some(x)) {
                break;
            }
        }
    }
    crate::guns::broadcast::forced_projectile_effect(world, gun, &s.prefab, from, velocity, s.seed, s.distance);
}

/// `entity.IsNpc && GetFaction() != Horror && !(entity is BasePet)`: the AI does not shoot its
/// own kind (animals included); scarecrows it does.
fn ignored(world: &World, x: Entity) -> bool {
    (super::is(world, x) && !super::is_scarecrow(world, x)) || crate::animal::is(world, x)
}

/// port: BaseProjectile.ServerUse.ProcessHit — `OnAttacked`, `ServerProjectileHit`, then the
/// Flesh impact on a player or NPC.
fn process_hit(world: &mut World, x: Entity, ammo: &AmmoDef, mut info: HitInfo) {
    let player = world.get::<Player>(x).is_some();
    if !player {
        crate::melee::on_attacked(world, x, &mut info);
        crate::guns::impact::server_projectile_hit(world, ammo, &info);
    }
    if world.get_entity(x).is_err() || !(player || super::is(world, x)) {
        return;
    }
    let (p, q) = crate::parent::frame(world, x);
    info.hit_position_local = q.rotate_inv(info.hit_position_world - p);
    info.hit_normal_local = q.rotate_inv(info.hit_normal_world);
    info.hit_material = world.resource::<crate::truth::StringPool>().get("Flesh");
    crate::combat::effects::impact_effect(world, &info, None);
}
