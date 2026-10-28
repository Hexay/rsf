//! `FireBall` (explosive 5.56's `fireball_small`, from `ItemModProjectileSpawn`): created where a
//! projectile landed, it falls to rest (`item_physics`), then every `tickRate` its `Think` heats
//! what is within its radius until its lifetime ends. Under a replay its rolls — whether an impact
//! spawns one, when and where it rests, its lifetime — are the recording's (`gather::pins`
//! `fireballs`); otherwise `SimRng`, not Unity's draws. TODO: `WaterFactor`/splash extinguish;
//! `TryToSpread` and `CanMerge` (fireball_small has no spread entity and `canMerge` off).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use rsf_physics::math::unity::normalized_managed as normalized;

use super::explosive::{has_flag, set_flag};
use super::world_object::{EntityFlags, flags};
use crate::combat::damage::HEAT;
use crate::combat::hit::HitInfo;
use crate::combat::hurt::Combat;
use crate::entity::guards::is_visible_from;
use crate::entity::player::{Player, life};
use crate::entity::{Transform, kill, network, spawn};
use crate::gather::pins::{FirePin, SpawnPins};
use crate::physics::Physics;
use crate::sim::{SimRng, SimTime};
use crate::truth::Prefabs;
use crate::truth::fireball::FireBallFields;
use crate::truth::projectile_mods::ImpactSpawn;
use crate::weapons::explosive::radius::vis_entities;

/// `BaseEntity.Flags.OnFire`.
const ON_FIRE: i32 = 0x4;
/// `FireBall.StationaryFlag`.
const STATIONARY: i32 = flags::RESERVED1;
/// `ItemModProjectileSpawn`'s `GamePhysics.LineOfSight` mask, with `projectile_terraincheck` and
/// `projectile_vehiclecheck` on (their defaults).
const SPAWN_LOS_MASK: i32 = 1_075_904_512 | 0x80_0000 | 0x800_0000;
/// How close a recorded fireball's spawn must be to ours to be the same impact's.
const PIN_MATCH: f32 = 0.25;
/// `Vis.Entities` in `DoRadialDamage` adds layer 15 (Player Server) to `AttackLayers`.
const PLAYER_SERVER: i32 = 0x8000;
const FIRE_EFFECT: &str = "assets/bundled/prefabs/fx/impacts/additive/fire.prefab";

#[derive(Component, Debug, Clone)]
pub struct FireBall {
    fields: FireBallFields,
    next_think: f32,
    die_at: f32,
    /// Pinned: when its `Think` first finds it stationary, and where it lies then.
    rest: Option<(f32, PVec3)>,
    last_pos: PVec3,
}

fn v3(a: [f32; 3]) -> PVec3 {
    rsf_physics::v3(a[0], a[1], a[2])
}

/// The recording's fireball spawned at `at`, removed from the unmatched ones; `None` under a
/// replay without one there, `Some(None)` when nothing is pinned (roll for it).
fn pinned(world: &mut World, at: PVec3) -> Option<Option<FirePin>> {
    let Some(mut pins) = world.get_resource_mut::<SpawnPins>() else {
        return Some(None);
    };
    let Some(list) = pins.fireballs.as_mut() else {
        return Some(None);
    };
    let i = list
        .iter()
        .position(|p| crate::entity::tick_history::magnitude(v3(p.pos) - at) < PIN_MATCH)?;
    Some(Some(list.remove(i)))
}

/// port: ItemModProjectileSpawn.ServerProjectileHit — each chance: the roll, line of sight from
/// the attack's start to just short of the hit, the entity (and a spread velocity when the angle
/// is set).
pub fn create_on_impact(world: &mut World, s: &ImpactSpawn, info: &HitInfo) {
    let velocity = info.projectile.as_ref().map_or(PVec3::ZERO, |p| p.velocity);
    let dir = normalized(velocity);
    let at = info.hit_position_world - dir * 0.1;
    for _ in 0..s.chances {
        let pin = match pinned(world, at) {
            None => continue,
            Some(Some(p)) => Some(p),
            Some(None) if world.resource_mut::<SimRng>().range(0.0, 1.0) < s.chance => None,
            Some(None) => continue,
        };
        let game = world.resource::<Physics>().game();
        if !game.line_of_sight(info.point_start, at, SPAWN_LOS_MASK, 0.0, 0.0, None) {
            continue;
        }
        let Some(e) = spawn_fireball(world, &s.prefab, at, pin) else { continue };
        if s.spread_angle > 0.0 && pin.is_none() {
            let cone = super::launcher::aim_cone_direction(world, s.spread_angle, normalized(info.hit_normal_world));
            let speed = world.resource_mut::<SimRng>().range(s.velocity.0, s.velocity.1);
            crate::item_physics::launch(world, e, cone * speed);
        }
    }
}

/// The entity, `FireBall.ServerInit` (Think phase, lifetime, `OnFire`) and its spawn snapshot.
fn spawn_fireball(world: &mut World, path: &str, at: PVec3, pin: Option<FirePin>) -> Option<Entity> {
    let prefab = world.resource::<Prefabs>().id_of(path)?;
    let fields = world.resource::<Prefabs>().get(prefab)?.fields.fireball?;
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let e = spawn::create_prefab(world, prefab, at.into(), crate::math::Vec3::ZERO, one)?;
    let now = world.resource::<SimTime>().seconds();
    let tick = fields.tick_rate;
    let (phase, life) = match pin {
        Some(p) => {
            let first = p.rest_after.map_or(tick, |r| r - (r / tick).floor() * tick);
            (first, p.life.unwrap_or(f32::INFINITY))
        }
        None => {
            let mut rng = world.resource_mut::<SimRng>();
            let phase = rng.range(0.0, 1.0);
            let num = rng.range(fields.life_time.0, fields.life_time.1);
            (phase, num * rng.range(0.9, 1.1))
        }
    };
    let rest = pin.and_then(|p| Some((now + p.rest_after?, v3(p.rest?))));
    world.entity_mut(e).insert((
        FireBall { fields, next_think: now + phase, die_at: now + life, rest, last_pos: at },
        EntityFlags(ON_FIRE),
    ));
    if pin.is_none() {
        crate::item_physics::launch(world, e, PVec3::ZERO);
    }
    network::send_network_update_immediate(world, e);
    Some(e)
}

/// Every frame: each fireball's `Think`s due, then its `Extinguish`.
pub fn tick(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let due: Vec<Entity> = world
        .query::<(Entity, &FireBall)>()
        .iter(world)
        .filter(|(_, f)| f.next_think <= now || f.die_at <= now)
        .map(|(e, _)| e)
        .collect();
    for e in due {
        while world.get::<FireBall>(e).is_some_and(|f| f.next_think <= now && f.next_think < f.die_at) {
            think(world, e);
        }
        if world.get::<FireBall>(e).is_some_and(|f| f.die_at <= now) {
            kill::kill(world, e);
        }
    }
}

/// port: FireBall.Think — stationary when it has stopped (pinned: from its recorded rest), the
/// flag sent on change, and heat while stationary.
fn think(world: &mut World, e: Entity) {
    let Some(mut f) = world.get::<FireBall>(e).cloned() else { return };
    let t = f.next_think;
    f.next_think += f.fields.tick_rate;
    let pos: PVec3 = world.get::<Transform>(e).map_or(PVec3::ZERO, |x| x.position.into());
    let stationary = match f.rest {
        Some((at, rest)) => {
            if t + 1e-3 >= at {
                if let Some(mut x) = world.get_mut::<Transform>(e) {
                    x.position = rest.into();
                }
            }
            t + 1e-3 >= at
        }
        None => world.get::<crate::item_physics::ItemBody>(e).is_none() && pos == f.last_pos,
    };
    f.last_pos = pos;
    world.entity_mut(e).insert(f.clone());
    if stationary != has_flag(world, e, STATIONARY) {
        set_flag(world, e, STATIONARY, stationary);
    }
    if stationary {
        radial_damage(world, e, &f.fields);
    }
}

fn alive_target(world: &World, t: Entity) -> bool {
    if let Some(p) = world.get::<Player>(t) {
        return p.lifestate == life::ALIVE;
    }
    world.get::<Combat>(t).is_some_and(|c| !c.dead && c.health > 0.0)
}

/// port: FireBall.DoRadialDamage — `damagePerSecond × tickRate` heat to every live combat entity
/// on the mask within `radius` of a point `0.75 × radius` above it that can see that point; the
/// initiator is the fireball itself (impact spawns have no creator). No vehicles here.
fn radial_damage(world: &mut World, e: Entity, f: &FireBallFields) {
    let pos: PVec3 = world.get::<Transform>(e).map_or(PVec3::ZERO, |x| x.position.into());
    let center = pos + rsf_physics::v3(0.0, f.radius * 0.75, 0.0);
    let amount = f.damage_per_second * f.tick_rate;
    for t in vis_entities(world, center, f.radius, f.attack_layers | PLAYER_SERVER) {
        if t == e || !alive_target(world, t) || !is_visible_from(world, t, center, f32::INFINITY) {
            continue;
        }
        if world.get::<Player>(t).is_some() {
            crate::combat::effects::run_on(world, FIRE_EFFECT, t, 0, rsf_physics::v3(0.0, 1.0, 0.0), PVec3::UP, 0, 0);
        }
        let at: PVec3 = world.get::<Transform>(t).map_or(pos, |x| x.position.into());
        let mut h = HitInfo {
            initiator: Some(e),
            did_hit: true,
            hit_position_world: at,
            point_start: pos,
            point_end: at,
            ..Default::default()
        };
        h.damage_types.0[HEAT] += amount;
        crate::melee::on_attacked(world, t, &mut h);
    }
}
