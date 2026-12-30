//! Shots the recording's NPCs fired (rsf.pins `npc_shots`, read off vanilla's probes): the AI's
//! `BaseProjectile.ServerUse` — aim, seed, damage scale and which entities each shot hit where
//! are vanilla's (its trace saw vehicles and mounted players ours places differently); the damage,
//! impacts and the client-side effect are ours. A hit on a player is only its impact effect here:
//! its damage is pinned (`combat::npc_hits`).

use bevy_ecs::prelude::*;
use rsf_physics::math::unity::normalized_managed as normalized;
use rsf_physics::{Vec3, v3};
use serde::Deserialize;

use crate::clocks::sentry::scan::trace_all;
use crate::combat::hit::HitInfo;
use crate::entity::player::Player;
use crate::gather::pins::SpawnPins;
use crate::guns::magazine::{Magazine, ammo_def, weapon_fields};
use crate::truth::ItemDefinitions;
use crate::truth::projectile::{AmmoDef, WeaponFields};
use crate::weapons::launcher::AIM_CONE;

/// `ServerUse`'s `GamePhysics.TraceAll` mask and length.
const MASK: i32 = 1_220_225_793;
const RANGE: f32 = 300.0;
/// A mounted owner's effect starts `vector3 × 6` ahead of its eyes.
const MOUNTED_OFFSET: f32 = 6.0;

#[derive(Deserialize, Debug, Clone)]
pub struct ShotHit {
    pub ent: u64,
    /// `hit.point`; `None`: unprobed, ours' ray finds it.
    #[serde(default)]
    pub point: Option<[f32; 3]>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct NpcShot {
    /// Pins'-clock seconds.
    pub t: f64,
    /// The gun's (held entity's) net id.
    pub gun: u64,
    pub prefab: String,
    /// The effect's start: the owner's eyes (plus `vector3 × 6` when mounted).
    pub pos: [f32; 3],
    pub velocity: [f32; 3],
    pub seed: i32,
    pub distance: f32,
    /// The trace's origin, when probed.
    #[serde(default)]
    pub eyes: Option<[f32; 3]>,
    /// Unprobed eyes: `pos` less `dir × 6`.
    #[serde(default)]
    pub mounted: Option<bool>,
    /// `GetDamageScale × damageModifier × npcDamageScale`.
    #[serde(default)]
    pub scale: Option<f32>,
    #[serde(default)]
    pub hits: Vec<ShotHit>,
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

fn v(p: [f32; 3]) -> Vec3 {
    v3(p[0], p[1], p[2])
}

/// port: BaseProjectile.ServerUse (an NPC owner) — the pinned shot's hits, then its effect.
#[crate::probe::hit]
fn fire(world: &mut World, s: &NpcShot) {
    // the pin holds the direction; its recorded draw is spent, or the next turret would aim with it
    crate::rand::pinned(world, AIM_CONE, crate::rand::UnityRandom::inside_unit_circle);
    let gun = crate::entity::id_pins::pinned_entity(world, s.gun);
    // a gun ours equipped itself (`held::set_owner_player`) has no recorded parent
    let owner = gun
        .and_then(|g| crate::children::parent_of(world, g).or_else(|| crate::entity::held_port::get_owner_player(world, g)))
        .filter(|&o| super::is(world, o));
    let (Some(gun), Some(owner)) = (gun, owner) else {
        tracing::debug!("npc shot at {}: gun {} is {gun:?} here, its owner no NPC", s.t, s.gun);
        return;
    };
    let velocity = v(s.velocity);
    if let (Some(scale), Some(ammo), Some(fields)) = (s.scale, magazine_ammo(world, gun), weapon_fields(world, gun)) {
        let dir = normalized(velocity);
        let from = match (s.eyes, s.mounted) {
            (Some(e), _) => v(e),
            (None, Some(true)) => v(s.pos) - dir * MOUNTED_OFFSET,
            _ => v(s.pos),
        };
        let shooter = Shooter { gun, owner, from, dir, scale, ammo, fields };
        for h in &s.hits {
            shooter.hit(world, h);
        }
    }
    crate::guns::broadcast::forced_projectile_effect(world, gun, &s.prefab, v(s.pos), velocity, s.seed, s.distance);
}

struct Shooter {
    gun: Entity,
    owner: Entity,
    from: Vec3,
    dir: Vec3,
    scale: f32,
    ammo: AmmoDef,
    fields: WeaponFields,
}

impl Shooter {
    /// Where ours' ray meets the hit entity's collider (point, normal); unmet: the pinned point
    /// (else the entity's position) facing the shooter.
    fn contact(&self, world: &World, x: Entity, pinned: Option<Vec3>) -> (Vec3, Vec3) {
        let len = pinned.map_or(RANGE, |p| (crate::entity::tick_history::magnitude(p - self.from) + 0.5).min(RANGE));
        let met = trace_all(world, self.from, self.dir, len, MASK).into_iter().find(|(_, e)| *e == Some(x));
        match (pinned, met) {
            (Some(p), Some((h, _))) => (p, h.normal),
            (None, Some((h, _))) => (h.point, h.normal),
            (p, None) => (p.or_else(|| crate::entity::bounds::position(world, x)).unwrap_or(self.from), -self.dir),
        }
    }

    /// One accepted hit: `HitInfo` as `ServerUse` fills it, `CalculateDamage`, the scale, `ProcessHit`.
    fn hit(&self, world: &mut World, h: &ShotHit) {
        let Some(x) = crate::entity::id_pins::pinned_entity(world, h.ent).filter(|&x| world.get_entity(x).is_ok()) else {
            return;
        };
        let (point, normal) = self.contact(world, x, h.point.map(v));
        let mut info = HitInfo {
            initiator: Some(self.owner),
            weapon: Some(self.gun),
            do_hit_effects: self.ammo.projectile.do_hit_effects,
            did_hit: true,
            point_start: self.from,
            point_end: point,
            hit_position_world: point,
            hit_normal_world: normal,
            hit_entity: Some(x),
            ..Default::default()
        };
        let modifier = crate::guns::attachments::projectile_modifier(world, self.gun, &self.fields);
        crate::guns::attack::calculate_damage(&self.ammo.projectile, &mut info, modifier, 1.0);
        info.damage_types.scale_all(self.scale);
        process_hit(world, x, &self.ammo, info, false);
    }
}

/// port: BaseProjectile.ServerUse.ProcessHit — `OnAttacked`, `ServerProjectileHit`, then the
/// Flesh impact on a player or NPC. `attack_players` false: a player's damage is pinned.
#[crate::probe::hit]
pub(crate) fn process_hit(world: &mut World, x: Entity, ammo: &AmmoDef, mut info: HitInfo, attack_players: bool) {
    let player = world.get::<Player>(x).is_some();
    if !player || attack_players {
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
