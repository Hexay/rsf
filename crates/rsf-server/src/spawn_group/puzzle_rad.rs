//! PuzzleReset's pre-reset radiation: a `TwoTierRadiationZoneSphere` (truth radiation.json
//! `prefabs`: its Inner and Outer `TriggerRadiation`) created under the reset at
//! `playerDetectionOrigin`, levelled by `SetRadiusRadiationAmount`. The zone's spheres dose through
//! `metabolism::radiation::OwnedZones` while active. An AIZ reset (`CheckSleepingAIZForPlayers`)
//! gets a box only under an AIZ: not ported (`initialise`).

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, Vec3 as PVec3};

use super::puzzle_tick::{Cfg, Convars};
use crate::metabolism::radiation::{OwnedZones, PrefabTriggers, Zone};
use crate::truth::radiation::Shape;

const SPHERE_PATH: &str = "assets/prefabs/io/electric/generators/twotierradiationsphere.prefab";
/// `PuzzleReset.BlockedWarningPhrase`
const BLOCKED_WARNING: (&str, &str) = ("monument.blocked.warning", "This monument is resetting, please leave the area!");
/// The zone triggers' `interestLayers` (Player (Server)).
const PLAYER_MASK: i32 = 131_072;
/// SetRadiusRadiationAmount's hurt at full level.
const FULL_HURT: f32 = 25.0;

/// `PuzzleReset.radiationZone` once created: inner, outer, `gameObject.activeSelf` and the
/// tiers' `RadiationAmountOverride` (0 when off: the zones keep the last level they dosed with).
#[derive(Component, Debug, Clone)]
pub struct RadiationZone {
    pub inner: Zone,
    pub outer: Zone,
    pub active: bool,
    pub overrides: [f32; 2],
}

/// port: PuzzleReset.ScaleRadiusByConVar
#[crate::probe::hit]
fn scale_radius(c: &Convars, radius: f32) -> f32 {
    (radius * c.radius_multiplier).min(radius + c.max_radius_increase)
}

/// port: PuzzleReset.InitialiseRadiationTriggers (sphere branch): created once at the origin
/// (unrotated: the height floors are along y, the spheres symmetric), then sized each call.
#[crate::probe::hit]
fn initialise(world: &mut World, sender: Entity, cfg: &Cfg, c: &Convars) {
    if cfg.check_aiz {
        // the AIZ branch: a box only under an AIZ (GetAIZone; none registered on w3500's boot)
        if crate::npc::brain::zone_exists_at(world, [cfg.position.x, cfg.position.y, cfg.position.z]) {
            // TODO: TwoTierRadiationZoneBox (twotierradiationbox.prefab sized to the AIZ)
            tracing::debug!("puzzle radiation: AIZ box zone at {:?} not ported", cfg.position);
        }
        return;
    }
    if world.get::<RadiationZone>(sender).is_none() {
        let Some(tpl) = world.get_resource::<PrefabTriggers>().and_then(|p| p.0.get(SPHERE_PATH)).cloned() else {
            return tracing::warn!("puzzle radiation: {SPHERE_PATH} missing from radiation.json");
        };
        let at: PVec3 = cfg.origin.unwrap_or(cfg.position).into();
        let zone = |name: &str| {
            let (_, v) = tpl.iter().find(|(p, _)| p == name)?;
            Some(Zone { v: v.clone(), position: at, rotation: Quat::IDENTITY, lossy_scale: rsf_physics::v3(1.0, 1.0, 1.0) })
        };
        let (Some(inner), Some(outer)) = (zone("Inner"), zone("Outer")) else { return };
        world.entity_mut(sender).insert(RadiationZone { inner, outer, active: false, overrides: [0.0; 2] });
    }
    let (r, r2) = (cfg.radius, scale_radius(c, cfg.radius));
    let Some(mut z) = world.get_mut::<RadiationZone>(sender) else { return };
    z.inner.v.shape = Shape::Sphere(r);
    z.outer.v.shape = Shape::Sphere(r2);
    z.inner.v.min_local_height = Some(-r + cfg.min_height);
    z.outer.v.min_local_height = Some(-r2 + (r2 - r) + cfg.min_height);
}

/// port: PuzzleReset.SetRadiusRadiationAmount — level, bypass armor, the above-ground flag; at
/// full level every player in the inner sphere takes 25 Radiation unprotected.
#[crate::probe::hit]
pub fn set_amount(world: &mut World, sender: Entity, cfg: &Cfg, can_rad: bool, amount: f32) {
    let c = world.get_resource::<Convars>().copied().unwrap_or_default();
    let n = if can_rad { amount } else { 0.0 };
    if can_rad {
        initialise(world, sender, cfg, &c);
    }
    let Some(mut zm) = world.get_mut::<RadiationZone>(sender) else { return };
    let z = &mut *zm;
    z.active = n > 0.0;
    z.overrides = [n * c.radiation_amount, n * 10.0];
    for (t, level) in [(&mut z.inner, z.overrides[0]), (&mut z.outer, z.overrides[1])] {
        if level > 0.0 {
            t.v.amount = level;
        }
        t.v.bypass_armor = true;
        t.v.ignore_above_ground = cfg.ignore_above_ground;
    }
    let z = z.clone();
    let mut owned = world.remove_resource::<OwnedZones>().unwrap_or_default();
    if z.active {
        owned.0.insert(sender, vec![z.inner.clone(), z.outer.clone()]);
    } else {
        owned.0.remove(&sender);
    }
    world.insert_resource(owned);
    if n < 1.0 || !z.active {
        return;
    }
    // IsUnderground: not modelled, every player is above ground
    if cfg.ignore_above_ground {
        return;
    }
    for p in contents(world, &z.inner) {
        crate::combat::hurt_call::hurt_amount(world, p, FULL_HURT, crate::combat::damage::RADIATION, None, false);
    }
}

/// port: PuzzleReset.ResetTick's NotifyRadiationZone, over Inner then Outer: each human player
/// once gets the blocked-warning toast.
#[crate::probe::hit]
pub fn notify(world: &mut World, sender: Entity, cfg: &Cfg) {
    let enabled = world.get_resource::<Convars>().copied().unwrap_or_default().warnings;
    let Some(z) = world.get::<RadiationZone>(sender).filter(|z| z.active && enabled).cloned() else { return };
    if cfg.ignore_above_ground {
        return;
    }
    let mut sent: Vec<Entity> = Vec::new();
    for t in [&z.inner, &z.outer] {
        for p in contents(world, t) {
            if !crate::npc::is(world, p) && !sent.contains(&p) {
                sent.push(p);
                crate::building::errors::show_toast(world, p, BLOCKED_WARNING, &[]);
            }
        }
    }
}

/// `TriggerRadiation.entityContents`: players whose colliders overlap the sphere.
pub(super) fn contents(world: &World, t: &Zone) -> Vec<Entity> {
    let (Shape::Sphere(r), Some(phys)) = (t.v.shape, world.get_resource::<crate::physics::Physics>()) else { return Vec::new() };
    let found = crate::building::vis::entities(world, phys, t.position, r, PLAYER_MASK);
    found.into_iter().filter(|&e| world.get::<crate::entity::player::Player>(e).is_some() || crate::npc::is(world, e)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn template(name: &str, falloff: f32) -> (String, crate::truth::radiation::RadiationVolume) {
        let v = crate::truth::radiation::RadiationVolume {
            amount: 10.0,
            bypass_armor: false,
            scale_by_armor: false,
            falloff,
            per_axis: None,
            shape: Shape::Sphere(0.5),
            position: [0.0; 3],
            rotation: [0.0; 4],
            lossy_scale: [1.0; 3],
            use_los: false,
            increase_near_center: true,
            min_local_height: None,
            ignore_above_ground: false,
        };
        (name.to_owned(), v)
    }

    #[test]
    fn harbor_reset_zone_levels_and_sizes() {
        let mut world = World::new();
        let mut p = PrefabTriggers::default();
        p.0.insert(SPHERE_PATH.into(), vec![template("Inner", 1.0), template("Outer", 0.5)]);
        world.insert_resource(p);
        let sender = world.spawn_empty().id();
        let cfg = Cfg { origin: Some(crate::math::Vec3::new(52.0, 4.7, 152.0)), radius: 7.0, radiation_reset: true, ..Default::default() };
        set_amount(&mut world, sender, &cfg, true, 0.5);
        let z = &world.resource::<OwnedZones>().0[&sender];
        assert_eq!((z[0].v.shape, z[1].v.shape), (Shape::Sphere(7.0), Shape::Sphere(10.5)));
        assert_eq!((z[0].v.amount, z[1].v.amount), (1.5, 5.0));
        assert_eq!((z[0].v.min_local_height, z[1].v.min_local_height), (Some(-7.0), Some(-7.0)));
        assert!(z[0].v.bypass_armor && z[1].v.bypass_armor);
        set_amount(&mut world, sender, &cfg, true, 0.0);
        assert!(world.resource::<OwnedZones>().0.is_empty());
        assert!(!world.get::<RadiationZone>(sender).unwrap().active);
    }
}
