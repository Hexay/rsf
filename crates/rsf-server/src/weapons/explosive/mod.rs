//! `TimedExplosive` and `DudTimedExplosive` (satchel, C4, beancan, rockets): spawned thrown or
//! launched, a fuse (`SetFuse` → `Explode`), sticking to what they hit (`stick`), the explosion's
//! effect and damage (`radius`), and the dud's fizzle and pickup (`dud`).

pub mod dud;
pub mod flame;
pub mod radius;
pub mod stick;
pub mod timed_port;
mod vector_fields;

use bevy_ecs::prelude::*;
use rsf_net::DestroyMode;
use rsf_physics::Vec3 as PVec3;
use rsf_proto::generated::protobuf::{DudExplosive, Entity as ProtoEntity};

use super::flight::Body;
use super::world_object::{EntityFlags, flags};
use crate::entity::bounds::rotation_of;
use crate::entity::net_cached::with_query;
use crate::entity::save::SaveInfo;
use crate::entity::{NetworkDirty, Networkable, Transform, kill};
use crate::rand;
use crate::sim::SimTime;
use crate::truth::Prefabs;
use crate::truth::weapon::ExplosiveFields;

/// A live `TimedExplosive`'s server state.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Explosive {
    /// `creatorEntity`: the thrower (the HitInfo initiator of its damage).
    pub creator: Option<Entity>,
    /// `Invoke(Explode, fuse)`: sim seconds.
    pub explode_at: Option<f32>,
    /// `DudTimedExplosive.explodeTime`, realtime (the save's fuse time left).
    pub explode_time: f32,
    /// `Invoke(KillMessage, 1200)` of a dud.
    pub kill_at: Option<f32>,
    pub hit_normal: Option<PVec3>,
    pub only_damage_parent: bool,
    pub dud_chance: f32,
    /// `predictedThrower`: gets `Client_BodyVelocity` while it flies.
    pub predicted_thrower: Option<Entity>,
    /// `ServerProjectile.ignoreEntity`: `IsAValidHit` skips it (a catapult's own boulders).
    pub ignore: Option<Entity>,
}

/// The prefab's `TimedExplosive` fields.
pub fn fields(world: &World, e: Entity) -> Option<ExplosiveFields> {
    let id = world.get::<Networkable>(e)?.prefab_id;
    world.resource::<Prefabs>().get(id)?.fields.weapon.explosive.clone()
}

pub fn has_flag(world: &World, e: Entity, f: i32) -> bool {
    world.get::<EntityFlags>(e).is_some_and(|x| x.0 & f != 0)
}

/// `SetFlag(f, on)` + `SendNetworkUpdate`.
pub fn set_flag(world: &mut World, e: Entity, f: i32, on: bool) {
    let mut fl = world.get::<EntityFlags>(e).copied().unwrap_or_default();
    fl.0 = if on { fl.0 | f } else { fl.0 & !f };
    world.entity_mut(e).insert((fl, NetworkDirty));
}

impl Explosive {
    pub fn new(creator: Option<Entity>) -> Self {
        Self {
            creator,
            explode_at: None,
            explode_time: 0.0,
            kill_at: None,
            hit_normal: None,
            only_damage_parent: false,
            dud_chance: 0.0,
            predicted_thrower: None,
            ignore: None,
        }
    }
}

/// port: TimedExplosive.ServerInit — the prefab's `onlyDamageParent`/`dudChance` over what the
/// creator set, a resting body unless it was given a velocity, then
/// `SetFuse(GetRandomTimerTime())`. The caller created the entity (`create_prefab`) and sends
/// the spawn snapshot after.
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let Some(f) = fields(world, e) else {
        return;
    };
    let mut x = world
        .get::<Explosive>(e)
        .cloned()
        .unwrap_or_else(|| Explosive::new(None));
    x.only_damage_parent |= f.only_damage_parent;
    x.dud_chance = f.dud.as_ref().map_or(0.0, |d| d.dud_chance);
    world.entity_mut(e).insert(x);
    if world.get::<EntityFlags>(e).is_none() {
        // a loaded one keeps its saved flags (a lit smoke grenade's On/Open)
        let saved = crate::base::flags::get(world, e);
        world.entity_mut(e).insert(EntityFlags(saved));
    }
    if world.get::<Body>(e).is_none() {
        let b = Body::new(world, e, PVec3::ZERO);
        world.entity_mut(e).insert(b);
    }
    let fuse = random_timer_time(world, &f);
    set_fuse(world, e, fuse);
}

/// port: TimedExplosive.GetRandomTimerTime — a dud's
/// fuse is a third (15 %) or three times (15 % of the rest) as long.
/// port: DudTimedExplosive.GetRandomTimerTime
#[crate::probe::hit]
fn random_timer_time(world: &mut World, f: &ExplosiveFields) -> f32 {
    // The dud override wraps the base call, so its call spans both draws.
    let site = if f.dud.is_some() {
        "DudTimedExplosive.GetRandomTimerTime"
    } else {
        "TimedExplosive.GetRandomTimerTime"
    };
    // the census keys a draw by its innermost method: the base call's is TimedExplosive's
    let t = rand::range_as(world, site, "TimedExplosive.GetRandomTimerTime", f.timer_min, f.timer_max);
    if f.dud.is_none() {
        return t;
    }
    let scale = if rand::range(world, site, 0.0, 1.0) <= 0.15 {
        0.334
    } else if rand::range(world, site, 0.0, 1.0) <= 0.15 {
        3.0
    } else {
        1.0
    };
    t * scale
}

/// port: TimedExplosive.SetFuse — `Invoke(Explode, fuse)`, Reserved2;
/// a dud also lights its wick (On) and forgets its kill timer.
/// port: DudTimedExplosive.SetFuse
#[crate::probe::hit]
pub fn set_fuse(world: &mut World, e: Entity, fuse: f32) {
    let now = crate::determinism::start::time(world);
    let real = crate::sim::realtime(world);
    let dud = fields(world, e).is_some_and(|f| f.dud.is_some());
    if let Some(mut x) = world.get_mut::<Explosive>(e) {
        x.explode_at = Some(now + fuse);
        if dud {
            x.explode_time = real + fuse;
            x.kill_at = None;
        }
    }
    set_flag(world, e, flags::RESERVED2, true);
    if dud {
        set_flag(world, e, flags::ON, true);
    }
}

/// The next fuse or dud kill timer, in sim seconds (the timers run on `Time.time`).
pub fn next_due(world: &mut World) -> Option<f32> {
    let shift = world.resource::<SimTime>().seconds() - crate::determinism::start::time(world);
    with_query::<&Explosive, (), _>(world, |q, world| {
        q.iter(world).flat_map(|x| [x.explode_at, x.kill_at]).flatten().min_by(f32::total_cmp)
    })
    .map(|t| t + shift)
}

/// The fuses and dud kill timers due now (the frame's `Invoke` pass).
pub fn tick(world: &mut World) {
    let now = crate::determinism::start::time(world);
    let mut due: Vec<(u64, Entity, bool)> = with_query::<(Entity, &Networkable, &Explosive), (), _>(world, |q, world| {
        q.iter(world)
            .filter_map(|(e, n, x)| {
                let boom = x.explode_at.is_some_and(|t| t <= now);
                let gone = x.kill_at.is_some_and(|t| t <= now);
                (boom || gone).then_some((n.id.0, e, boom))
            })
            .collect()
    });
    due.sort_by_key(|d| d.0);
    for (_, e, boom) in due {
        if world.get_entity(e).is_err() {
            continue;
        }
        if boom {
            if let Some(mut x) = world.get_mut::<Explosive>(e) {
                x.explode_at = None;
            }
            explode_virtual(world, e);
        } else {
            kill::kill(world, e);
        }
    }
}

/// The virtual `Explode()`: a supply signal's, a smoke grenade's, a dud's roll, else the blast.
pub fn explode_virtual(world: &mut World, e: Entity) {
    if crate::events::supply_signal::is_supply_signal(world, e) {
        crate::events::supply_signal::explode(world, e);
    } else if crate::deployable::quarry::survey::is_survey_charge(world, e) {
        crate::deployable::quarry::survey::explode(world, e);
    } else if crate::events::smoke_grenade::is_smoke_grenade(world, e) {
        crate::events::smoke_grenade::explode(world, e);
    } else {
        dud::explode(world, e);
    }
}

/// A just-created `ServerProjectile` explosive `x` `Spawn`ed (its fuse drawn, its spawn check run),
/// then given `creator` and `Explode()`d when it is still there; whether it was.
pub fn spawn_and_explode(world: &mut World, x: Entity, creator: Option<Entity>) -> bool {
    let body = Body::new(world, x, PVec3::ZERO);
    world.entity_mut(x).insert((Explosive::new(None), body));
    if !super::server_projectile::spawn(world, x) {
        return false;
    }
    if let Some(mut ex) = world.get_mut::<Explosive>(x) {
        ex.creator = creator;
    }
    explode_virtual(world, x);
    true
}

/// port: TimedExplosive.Explode(Vector3) — the explosion effect (broadcast), the damage
/// (`radius::damage`, `SeismicSensor.Notify`, NpcNoiseManager.OnExplosion), then `Kill(Gib)`. No
/// water (underwater/surface effects) or AI blinding.
#[crate::probe::hit]
pub fn explode(world: &mut World, e: Entity) {
    let Some(f) = fields(world, e) else {
        return;
    };
    if let Some(flame) = &f.flame {
        flame::flame_explode(world, e, flame);
    }
    // `GetComponent<Collider>().enabled = false`: it does not shadow its own blast.
    crate::entity::colliders::remove_colliders(world, e);
    let pos: PVec3 = world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into());
    if let Some(fx) = f.explosion_effect.as_deref() {
        let [x, y, z] = f.explosion_effect_offset;
        let off = rsf_physics::v3(x, y, z);
        let at = if f.offset_local {
            pos + rotation_of(world, e).rotate(off)
        } else {
            pos + off
        };
        let normal = explosion_normal(world, e, &f);
        super::effects::run_broadcast(world, fx, at, normal);
    }
    if !f.damage_types.is_empty() {
        let c = crate::entity::bounds::center_point(world, e);
        radius::damage(world, e, &f);
        crate::io::device::seismic_notify(world, [c.x, c.y, c.z], f.vibration_level);
        let creator = world.get::<Explosive>(e).and_then(|x| x.creator).filter(|&c| world.get_entity(c).is_ok());
        crate::animal::brain::noise::explosion(world, creator, pos.into());
    }
    if world.get_entity(e).is_ok() && !has_flag(world, e, flags::BROKEN) {
        kill::kill_mode(world, e, DestroyMode::GIB);
    }
}

/// port: TimedExplosive.GetExplosionNormal — forward, the orientation, else up; the hit normal
/// when it should match it. (No prefab here matches its velocity.)
#[crate::probe::hit]
fn explosion_normal(world: &World, e: Entity, f: &ExplosiveFields) -> PVec3 {
    let forward = rotation_of(world, e).rotate(rsf_physics::v3(0.0, 0.0, 1.0));
    let mut n = if f.explosion_uses_forward || f.explosion_matches_orientation {
        forward
    } else {
        PVec3::UP
    };
    if let (true, Some(h)) = (
        f.explosion_matches_normal,
        world.get::<Explosive>(e).and_then(|x| x.hit_normal),
    ) {
        n = h;
    }
    n
}

/// `DudTimedExplosive.Save` (`dudExplosive.fuseTimeLeft`) and `RFTimedExplosive.Save`
/// (`explosive.creatorID`; the disk `freq`: [`save_disk`]).
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(x) = world.get::<Explosive>(e) else {
        return;
    };
    let rf = world
        .get::<Networkable>(e)
        .and_then(|n| world.resource::<Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("RFTimedExplosive"));
    if rf {
        let creator_id = x
            .creator
            .and_then(|c| world.get::<crate::entity::player::Player>(c))
            .map_or(0, |p| p.userid);
        msg.explosive = Some(Box::new(rsf_proto::generated::protobuf::TimedExplosive {
            creator_id,
            ..Default::default()
        }));
    }
    if fields(world, e).is_some_and(|f| f.dud.is_some()) {
        save_dud(world, e, info, msg);
    }
}

/// port: DudTimedExplosive.Save
#[crate::probe::hit]
fn save_dud(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(x) = world.get::<Explosive>(e) else { return };
    msg.dud_explosive = Some(Box::new(DudExplosive { fuse_time_left: x.explode_time - info.real_time(world) }));
}

/// `RFTimedExplosive.Save`'s forDisk `explosive.freq` (`GetFrequency`: ours arms no RF C4, so
/// a loaded record's frequency, else the unset -1).
pub fn save_disk(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let Some(x) = msg.explosive.as_mut().filter(|_| world.get::<Explosive>(e).is_some()) else {
        return;
    };
    let loaded = world.get::<crate::persist::disk::DiskOnly>(e).and_then(|d| d.0.explosive.as_deref().map(|x| x.freq));
    x.freq = loaded.unwrap_or(-1);
}
