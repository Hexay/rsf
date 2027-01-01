//! `FireBall` (explosive 5.56's `fireball_small`, from `ItemModProjectileSpawn`): created where a
//! projectile landed, it falls to rest (`item_physics`), then every `tickRate` its `Think` heats
//! what is within its radius until its lifetime ends. Its rolls go through `crate::rand`; a
//! recording without draws pins them from its snapshots instead (`gather::pins` `fireballs`:
//! whether an impact spawns one, when and where it rests, its lifetime). A fireball restored
//! from the save and the spread ones a recording pins: `fire_pins`. Splash: `liquid::splash`.
//! TODO: `CanMerge` (no merging prefab is spawned yet).

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;
use rsf_physics::math::unity::normalized_managed as normalized;

use super::explosive::{has_flag, set_flag};
use super::world_object::{EntityFlags, Parented, flags};
use crate::combat::hit::HitInfo;
use crate::entity::invoke_handler::{InvokeHandler, invoke_randomized};
use crate::entity::{Transform, kill, network, spawn};
use crate::gather::pins::{FirePin, SpawnPins};
use crate::physics::Physics;
use crate::rand;
use crate::sim::SimTime;
use crate::truth::Prefabs;
use crate::truth::fireball::FireBallFields;
use crate::truth::projectile_mods::ImpactSpawn;

#[path = "fireball_damage.rs"]
mod damage;
use damage::radial_damage;
#[path = "fireball_spread.rs"]
mod spread;
use spread::try_to_spread;
#[path = "fireball_timers.rs"]
mod timers;
#[path = "fireball_merge.rs"]
mod merge;
pub use timers::{next_due, tick};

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
const SPAWN_SITE: &str = "ItemModProjectileSpawn.ServerProjectileHit";
const INIT_SITE: &str = "FireBall.ServerInit";
const THINK: &str = "FireBall.Think";
const EXTINGUISH: &str = "FireBall.Extinguish";
const SPREAD: &str = "FireBall.TryToSpread";

#[derive(Component, Debug, Clone)]
pub struct FireBall {
    fields: FireBallFields,
    next_think: f32,
    die_at: f32,
    /// `Invoke(TryToSpread, …)`; `None` once run or for a pinned one.
    spread_at: Option<f32>,
    generation: f32,
    /// Pinned: when its `Think` first finds it stationary, and where it lies then.
    rest: Option<(f32, PVec3)>,
    last_pos: PVec3,
    /// Pinned on the pins' clock (one `Think`, the `Extinguish`): set once that clock runs.
    on_clock: Option<(Option<f64>, Option<f64>)>,
    /// `creatorEntity`: its heat's initiator (else the fireball).
    pub creator: Option<Entity>,
    /// Pinned: vanilla's id, for `fire_pins::unrest`.
    uid: Option<u64>,
    /// `canMerge` (the prefab's until merged away).
    can_merge: bool,
    /// `deathTime` (realtime).
    death_time: f32,
}

impl FireBall {
    /// `ignoreNPC = true` (an NPC's flamethrower).
    pub fn ignore_npcs(&mut self) {
        self.fields.ignore_npc = true;
    }

    /// A restored fireball whose timers the recording pins: at rest where it was saved.
    pub fn on_clock(fields: FireBallFields, pos: PVec3, think: Option<f64>, die: Option<f64>, uid: u64) -> Self {
        Self {
            fields,
            next_think: f32::INFINITY,
            die_at: f32::INFINITY,
            spread_at: None,
            generation: 0.0,
            rest: Some((f32::NEG_INFINITY, pos)),
            last_pos: pos,
            on_clock: Some((think, die)),
            creator: None,
            uid: Some(uid),
            can_merge: false,
            death_time: f32::INFINITY,
        }
    }
}

fn v3(a: [f32; 3]) -> PVec3 {
    rsf_physics::v3(a[0], a[1], a[2])
}

/// The recording's fireball spawned at `at`, removed from the unmatched ones; `None` under a
/// snapshot-pinned replay without one there, `Some(None)` when its draws decide (roll for it).
fn pinned(world: &mut World, at: PVec3) -> Option<Option<FirePin>> {
    if rand::recorded(world, SPAWN_SITE) {
        return Some(None);
    }
    let pinned = world.get_resource::<SpawnPins>().is_some_and(|p| p.fireballs.is_some());
    if !pinned {
        return Some(None);
    }
    take_pin(world, at).map(Some)
}

/// The recording's unmatched fireball spawned within `PIN_MATCH` of `at`, taken.
pub(crate) fn take_pin(world: &mut World, at: PVec3) -> Option<FirePin> {
    let mut pins = world.get_resource_mut::<SpawnPins>()?;
    let list = pins.fireballs.as_mut()?;
    let i = list
        .iter()
        .position(|p| crate::entity::tick_history::magnitude(v3(p.pos) - at) < PIN_MATCH)?;
    Some(list.remove(i))
}

/// port: ItemModProjectileSpawn.ServerProjectileHit — each chance: the roll, line of sight from
/// the attack's start to just short of the hit, the entity (and a spread velocity when the angle
/// is set). `CreateEntity` made it at the origin and every `createOnImpact` prefab interpolates
/// (`m_Interpolate=1`): `pose_sync` may put it back there.
#[crate::probe::hit]
pub fn create_on_impact(world: &mut World, s: &ImpactSpawn, info: &HitInfo) {
    let velocity = info.projectile.as_ref().map_or(PVec3::ZERO, |p| p.velocity);
    let dir = normalized(velocity);
    let at = info.hit_position_world - dir * 0.1;
    for _ in 0..s.chances {
        let pin = match pinned(world, at) {
            None => continue,
            Some(Some(p)) => Some(p),
            Some(None) if rand::range(world, SPAWN_SITE, 0.0, 1.0) < s.chance => None,
            Some(None) => continue,
        };
        let game = world.resource::<Physics>().game();
        if !game.line_of_sight(info.point_start, at, SPAWN_LOS_MASK, 0.0, 0.0, None) {
            continue;
        }
        let Some(prefab) = world.resource::<Prefabs>().id_of(&s.prefab) else { continue };
        let Some(e) = spawn_fireball(world, prefab, at, pin) else { continue };
        if s.spread_angle > 0.0 && pin.is_none() {
            let cone = super::launcher::aim_cone_direction(world, s.spread_angle, normalized(info.hit_normal_world));
            let speed = rand::range(world, SPAWN_SITE, s.velocity.0, s.velocity.1);
            crate::item_physics::launch(world, e, cone * speed);
        }
        if pin.is_none() {
            crate::item_physics::pose_sync::moved_from_origin(world, e, false);
        }
    }
}

/// The entity, `FireBall.ServerInit` (Think phase, lifetime, `OnFire`) and its spawn snapshot.
pub(crate) fn spawn_fireball(world: &mut World, prefab: u32, at: PVec3, pin: Option<FirePin>) -> Option<Entity> {
    let fields = world.resource::<Prefabs>().get(prefab)?.fields.fireball.clone()?;
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let e = spawn::create_prefab(world, prefab, at.into(), crate::math::Vec3::ZERO, one)?;
    let now = world.resource::<SimTime>().seconds();
    let fb = match pin {
        Some(p) => {
            let tick = fields.tick_rate;
            let clock = crate::populate::pinned::clock(world);
            let rest_t = p.rest_at.zip(clock).map(|(r, c)| now + (r - c) as f32).or(p.rest_after.map(|r| now + r));
            let probed = p.think.zip(clock).map(|(t, c)| (if t >= c { t - c } else { (t - c).rem_euclid(f64::from(tick)) }) as f32);
            let first = probed.unwrap_or_else(|| p.rest_after.map_or(tick, |r| r - (r / tick).floor() * tick));
            FireBall {
                next_think: now + first,
                die_at: now + p.life.unwrap_or(f32::INFINITY),
                spread_at: None,
                generation: 0.0,
                rest: rest_t.zip(p.rest).map(|(r, at)| (r, v3(at))),
                last_pos: at,
                on_clock: None,
                creator: None,
                uid: p.uid,
                // pinned: the recording's lifetime stands
                can_merge: false,
                death_time: f32::INFINITY,
                fields,
            }
        }
        None => rolled(world, e, fields),
    };
    world.entity_mut(e).insert((fb, EntityFlags(ON_FIRE)));
    crate::item_physics::net_position::start_synced(world, e);
    if pin.is_none() {
        crate::item_physics::launch(world, e, PVec3::ZERO);
    }
    network::send_network_update_immediate(world, e);
    Some(e)
}

/// `CreateEntity`, `SetParent(parent)`, `Spawn`: a wreck crate's fireball, at the crate's origin and
/// facing world identity (ServerInit). Kinematic with its collider off, so never a body.
pub fn spawn_on(world: &mut World, prefab: u32, parent: Entity) -> Option<Entity> {
    let fields = world.resource::<Prefabs>().get(prefab)?.fields.fireball.clone()?;
    let at = world.get::<Transform>(parent)?.position;
    let e = spawn::create_prefab(world, prefab, at, crate::math::Vec3::ZERO, crate::math::Vec3::new(1.0, 1.0, 1.0))?;
    let on = Parented { parent, bone: 0, local_pos: PVec3::ZERO, local_rot: rsf_physics::Quat::IDENTITY };
    world.entity_mut(e).insert((on, crate::children::SpawnedBy(parent)));
    let fb = rolled(world, e, fields);
    crate::children::parenting::set_world_pose(world, e, at.into(), rsf_physics::Quat::IDENTITY);
    world.entity_mut(e).insert((fb, EntityFlags(ON_FIRE)));
    crate::item_physics::net_position::start_synced(world, e);
    crate::entity::colliders::remove_prefab_colliders(world, e);
    network::send_network_update_immediate(world, e);
    Some(e)
}

/// `transform.position` and `transform.localPosition`.
pub(super) fn positions(world: &World, e: Entity) -> (PVec3, PVec3) {
    let at = world.get::<Transform>(e).map_or(PVec3::ZERO, |x| x.position.into());
    match (crate::children::parenting::world_pose(world, e), world.get::<Parented>(e)) {
        (Some((p, _)), Some(par)) => (p, par.local_pos),
        _ => (at, at),
    }
}

/// port: FireBall.ServerInit's rolls — the `Think` phase, the lifetime and the spread time; under
/// lockstep its three invokes go on the `InvokeHandler` (vanilla runs a frame's due ones in list
/// order, not time order), else on the fireball's own timers (`tick`).
#[crate::probe::hit]
pub(super) fn rolled(world: &mut World, e: Entity, fields: FireBallFields) -> FireBall {
    let now = world.resource::<SimTime>().seconds();
    let phase = rand::range(world, INIT_SITE, 0.0, 1.0);
    let num = rand::range(world, INIT_SITE, fields.life_time.0, fields.life_time.1);
    let life = num * rand::range(world, INIT_SITE, 0.9, 1.1);
    let spread = num * rand::range(world, INIT_SITE, 0.3, 0.5);
    let handler = world.contains_resource::<InvokeHandler>();
    let death_time = merge::realtime(world) + life;
    if handler {
        invoke_randomized(world, e, THINK, phase, fields.tick_rate, 0.0);
        invoke_randomized(world, e, EXTINGUISH, life, -1.0, 0.0);
        invoke_randomized(world, e, SPREAD, spread, -1.0, 0.0);
    }
    let own = |t: f32| if handler { f32::INFINITY } else { now + t };
    FireBall {
        next_think: own(phase),
        die_at: own(life),
        spread_at: (!handler).then_some(now + spread),
        generation: 0.0,
        rest: None,
        last_pos: PVec3::ZERO,
        on_clock: None,
        creator: None,
        uid: None,
        can_merge: fields.can_merge,
        death_time,
        fields,
    }
}

/// The lockstep handler's run of a `FireBall.*` invoke; false for other methods.
pub fn run_method(world: &mut World, e: Entity, method: &str) -> bool {
    match method {
        THINK => think(world, e),
        EXTINGUISH => damage::extinguish_invoke(world, e, THINK),
        SPREAD => try_to_spread(world, e),
        _ => return false,
    }
    true
}

/// `Think`'s `IsStationary` at its due `t`, `pos` its `localPosition` (pinned: rested by its
/// recording and not unrested).
pub(super) fn is_stationary(world: &World, f: &FireBall, t: f32, pos: PVec3) -> bool {
    match f.rest {
        Some((at, _)) => t + 1e-3 >= at && !super::fire_pins::unrest(world, f.uid, t),
        None => {
            let (d, dt) = (pos - f.last_pos, crate::determinism::start::delta(world));
            crate::entity::tick_history::magnitude(rsf_physics::v3(d.x / dt, d.y / dt, d.z / dt)) < 0.05
        }
    }
}

/// port: FireBall.Think — stationary under 0.05 m/s of `localPosition` since the last `Think` over
/// this frame's `deltaTime` (`lastPos` starts at zero, so one on a crate is from its first `Think`;
/// pinned: from its recorded rest), the flag sent on change, and heat while stationary; out when more
/// than half under water or soaked.
#[crate::probe::hit]
fn think(world: &mut World, e: Entity) {
    let Some(mut f) = world.get::<FireBall>(e).cloned() else { return };
    let t = f.next_think;
    f.next_think += f.fields.tick_rate;
    let (pos, local) = positions(world, e);
    if let Some((at, rest)) = f.rest
        && t + 1e-3 >= at
        && let Some(mut x) = world.get_mut::<Transform>(e)
    {
        x.position = rest.into();
    }
    let stationary = is_stationary(world, &f, t, local);
    tracing::trace!(target: "rsf_server::weapons", "fireball think f{} {e:?} {pos:?} stationary {stationary}", world.resource::<crate::sim::SimTime>().frame);
    f.last_pos = local;
    world.entity_mut(e).insert(f.clone());
    if stationary != has_flag(world, e, STATIONARY) {
        if stationary {
            merge::merge(world, e, pos);
        }
        set_flag(world, e, STATIONARY, stationary);
    }
    if stationary {
        radial_damage(world, e, &f.fields);
    }
    if crate::vehicle::shore_drift::water_factor(world, e) > 0.5 || crate::liquid::splash::soaked(world, e, f.fields.water_to_extinguish) {
        kill::kill(world, e);
    }
}
