//! `DeployableSiegeExplosive` (deployed explosive and incendiary catapult ammo): any hit lights it
//! (`Hurt` deals none), it explodes 3–10 s later through a spawned `ExplosionEffect` explosive and
//! lights its unlit neighbours; a splash puts it out (`io::splash_targets`). `Ignite` has no
//! caller yet (the electric `Igniter` is not ported).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3};

use crate::base::flags::{self, RESERVED1};
use crate::combat::hit::HitInfo;
use crate::combat::hurt::{Outcome, base_hurt, die};
use crate::entity::invoke::Invoke;
use crate::entity::invoke_lockstep;
use crate::entity::Networkable;
use crate::math::unity as u;
use crate::weapons::explosive::Explosive;

/// `Vis.Entities` mask of the neighbour check (Deployed).
const NEIGHBOUR_MASK: i32 = 256;
pub const ACTUALLY_EXPLODE: &str = "DeployableSiegeExplosive.ActuallyExplode";

/// `creatorEntity`, set on `OnDeployed` (the deployer).
#[derive(Component, Debug, Clone, Copy)]
pub struct Creator(pub Entity);

pub fn is(world: &World, e: Entity) -> bool {
    super::prefab(world, e).is_some_and(|p| p.is("DeployableSiegeExplosive"))
}

fn field<T>(world: &World, e: Entity, name: &str, get: impl Fn(&serde_json::Value) -> Option<T>) -> Option<T> {
    get(super::prefab(world, e)?.io.as_ref()?.get(name)?)
}

fn num(world: &World, e: Entity, name: &str, default: f32) -> f32 {
    field(world, e, name, |v| v.as_f64()).map_or(default, |v| v as f32)
}

fn path(world: &World, e: Entity, name: &str) -> Option<String> {
    field(world, e, name, |v| v.as_str().map(str::to_owned))
}

/// port: DeployableSiegeExplosive.OnDeployed — the deployer is its creator.
#[crate::probe::hit]
pub fn on_deployed(world: &mut World, e: Entity, deployed_by: Entity) {
    if is(world, e) {
        world.entity_mut(e).insert(Creator(deployed_by));
    }
}

/// `Reserved1` and `Invoke(ActuallyExplode, Random.Range(MinimumFuseTime, MaximumFuseTime))`.
fn light(world: &mut World, e: Entity, site: &str) {
    flags::set(world, e, RESERVED1, true);
    let (min, max) = (num(world, e, "MinimumFuseTime", 3.0), num(world, e, "MaximumFuseTime", 10.0));
    let fuse = crate::rand::range(world, site, min, max);
    invoke_lockstep::invoke(world, e, Invoke::SiegeExplode, fuse);
}

/// port: DeployableSiegeExplosive.Hurt — lit already: nothing; else the hit with every damage
/// scaled to 0 (`BaseCombatEntity.Hurt`), then lit.
#[crate::probe::hit]
pub fn hurt(world: &mut World, e: Entity, info: &mut HitInfo) -> Outcome {
    if flags::has(world, e, RESERVED1) {
        return Outcome::Alive;
    }
    info.damage_types.scale_all(0.0);
    let dead = base_hurt(world, e, info, |w, i| crate::combat::structure::scale_damage(w, e, i)) && die(world, e);
    if dead {
        return Outcome::Died;
    }
    light(world, e, "DeployableSiegeExplosive.Hurt");
    Outcome::Alive
}

/// port: DeployableSiegeExplosive.Ignite
#[crate::probe::hit]
pub fn ignite(world: &mut World, e: Entity) {
    light(world, e, "DeployableSiegeExplosive.Ignite");
}

/// port: DeployableSiegeExplosive.PostServerLoad — a lit one's fuse is rolled again (the grid
/// registration is `io::splash_targets`).
#[crate::probe::hit]
pub fn post_server_load(world: &mut World) {
    let mut lit: Vec<(u64, Entity)> = world.query::<(Entity, &Networkable)>().iter(world).map(|(e, n)| (n.id.0, e)).collect();
    lit.retain(|&(_, e)| is(world, e) && flags::has(world, e, RESERVED1));
    lit.sort_unstable();
    for (_, e) in lit {
        light(world, e, "DeployableSiegeExplosive.PostServerLoad");
    }
}

/// port: DeployableSiegeExplosive.DoSplash's `CancelInvoke(ActuallyExplode)`.
#[crate::probe::hit]
pub fn cancel_fuse(world: &mut World, e: Entity) {
    invoke_lockstep::cancel(world, e, Invoke::SiegeExplode);
}

/// `ExplosionSpawnPoint` (components.json `SiegeExplosiveNodes`): world position and rotation.
fn spawn_point(world: &World, e: Entity) -> (PVec3, Quat) {
    let (root, q) = crate::entity::bounds::world_frame(world, e);
    let pose = super::prefab(world, e).and_then(|i| i.components.named_poses.iter().find(|(k, _)| k == "ExplosionSpawnPoint").and_then(|(_, v)| v.first().copied()));
    let (p, r) = pose.unwrap_or((PVec3::ZERO, Quat::IDENTITY));
    (root + u::rotate(q, p), u::mul(q, r))
}

/// port: DeployableSiegeExplosive.ActuallyExplode — the `ExplosionEffect` explosive spawned at
/// the spawn point (its fuse drawn, its spawn check run), given our creator and `Explode`d; the
/// `ExplosionImpact` effect at the point + `EffectOffset`; each unlit neighbour within
/// `NeighbourExplodeRadius` of our centre that we see takes `Hurt(3, Heat)`; then `Kill`.
#[crate::probe::hit]
pub fn actually_explode(world: &mut World, e: Entity) {
    if let Some(fx) = path(world, e, "ExplosionEffect") {
        let (at, rot) = spawn_point(world, e);
        explosion(world, e, &fx, at, rot);
        if let Some(impact) = path(world, e, "ExplosionImpact") {
            let off = field(world, e, "EffectOffset", |v| Some(rsf_physics::v3(v.get("x")?.as_f64()? as f32, v.get("y")?.as_f64()? as f32, v.get("z")?.as_f64()? as f32))).unwrap_or(PVec3::ZERO);
            crate::combat::effects::run_at(world, &impact, at + off, PVec3::ZERO, 0);
        }
        let radius = num(world, e, "NeighbourExplodeRadius", 2.0);
        let centre = crate::entity::bounds::center_point(world, e);
        for n in crate::weapons::explosive::radius::vis_entities(world, centre, radius, NEIGHBOUR_MASK) {
            if is(world, n) && !flags::has(world, n, RESERVED1) && crate::entity::guards::can_see(world, e, at, spawn_point(world, n).0) {
                crate::combat::hurt_call::hurt_amount(world, n, 3.0, crate::combat::damage::HEAT, Some(e), true);
            }
        }
    }
    crate::entity::kill::kill(world, e);
}

/// `CreateEntity(ExplosionEffect, position, rotation)` + `Spawn`, then its `creatorEntity` and
/// `Explode()` when it is still there.
fn explosion(world: &mut World, e: Entity, fx: &str, at: PVec3, rot: Quat) {
    let Some(prefab) = world.resource::<crate::truth::Prefabs>().id_of(fx) else { return };
    let one = crate::math::Vec3::new(1.0, 1.0, 1.0);
    let Some(x) = crate::entity::spawn::create_prefab(world, prefab, at.into(), u::euler_angles(rot).into(), one) else { return };
    let body = crate::weapons::flight::Body::new(world, x, PVec3::ZERO);
    world.entity_mut(x).insert((Explosive::new(None), body));
    if !crate::weapons::server_projectile::spawn(world, x) {
        return;
    }
    let creator = world.get::<Creator>(e).map(|c| c.0).filter(|&c| world.get_entity(c).is_ok());
    if let Some(mut ex) = world.get_mut::<Explosive>(x) {
        ex.creator = creator;
    }
    crate::weapons::explosive::explode_virtual(world, x);
}
