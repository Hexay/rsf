//! `StabilityEntity`'s support model and `StabilityCheck`.

use bevy_ecs::prelude::*;
use rsf_net::DestroyMode;

use super::links::{Links, entity_links};
use crate::config::ServerConfig;
use crate::entity::{NetworkDirty, Networkable};

/// `Stability.support_highest_stability`: a plain static, false (not a convar).
const SUPPORT_HIGHEST_STABILITY: bool = false;

/// `StabilityEntity.Support`: one of the entity's own male links and its socket's `support`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Support {
    pub link: usize,
    pub factor: f32,
}

/// `StabilityEntity`'s state.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct Stability {
    pub grounded: bool,
    pub cached_stability: f32,
    pub cached_distance_from_ground: i32,
    /// `None` until the first check (`InitializeSupports`).
    pub supports: Option<Vec<Support>>,
    pub strikes: i32,
    pub dirty: bool,
    /// `stabilityUpdateDepth`, for the update log only.
    pub update_depth: i32,
}

impl Stability {
    /// port: StabilityEntity.ResetState
    #[crate::probe::hit]
    pub fn new(grounded: bool) -> Self {
        Self {
            grounded,
            cached_stability: 0.0,
            cached_distance_from_ground: i32::MAX,
            supports: None,
            strikes: 0,
            dirty: false,
            update_depth: 0,
        }
    }
}

/// `BaseEntity.AllowInitChildSupports`: PlayerBoat's override only.
fn allow_init_child_supports(world: &World, parent: Entity) -> bool {
    crate::deployable::ctx::is(world, parent, "PlayerBoat")
}

/// port: StabilityEntity.ParentForcesFullStability — `BaseEntity.ForceChildFullStability` is true but for a
/// PlayerBoat's destructible wreck (Reserved18; `UseDestructibleWreckStability` and `DestructibleWrecksEnabled` on).
#[crate::probe::hit]
fn parent_forces_full_stability(world: &World, e: Entity) -> bool {
    use crate::deployable::ctx;
    crate::children::parent_of(world, e)
        .is_some_and(|p| !(ctx::is(world, p, "PlayerBoat") && ctx::has(world, p, crate::base::flags::RESERVED18)))
}

/// port: StabilityEntity.InitializeSupports — every male `StabilitySocket`/`ConstructionSocket`
/// link (none when grounded or parented without `AllowInitChildSupports`).
#[crate::probe::hit]
pub fn initialize_supports(world: &mut World, e: Entity) {
    let grounded = world.get::<Stability>(e).is_some_and(|s| s.grounded);
    let parented = crate::children::parent_of(world, e).is_some_and(|p| !allow_init_child_supports(world, p));
    let mut supports = Vec::new();
    if !grounded && !parented {
        entity_links(world, e, true);
        if let Some(l) = world.get::<Links>(e) {
            for (i, s) in l.def.sockets.iter().enumerate() {
                if let Some(factor) = s.support()
                    && s.male
                {
                    supports.push(Support { link: i, factor });
                }
            }
        }
    }
    if let Some(mut s) = world.get_mut::<Stability>(e) {
        s.supports = Some(supports);
    }
}

/// port: StabilityEntity.Support.SupportEntity — of the stability entities on this link, the one
/// nearest the ground (the first among equals), skipping `ignore` and `femaleNoStability` sockets.
#[crate::probe::hit]
fn support_entity(world: &World, e: Entity, link: usize, ignore: Entity) -> Option<Entity> {
    let links = world.get::<Links>(e)?;
    let mut best: Option<(Entity, &Stability)> = None;
    for &(o, j) in &links.links[link].connections {
        let Some(os) = world.get::<Stability>(o) else {
            continue;
        };
        let no_stability = world.get::<Links>(o).is_some_and(|ol| {
            let s = &ol.def.sockets[j];
            s.kind.construction().is_some() && s.female_no_stability
        });
        if o == e || o == ignore || no_stability {
            continue;
        }
        best = match best {
            None => Some((o, os)),
            Some((_, b))
                if SUPPORT_HIGHEST_STABILITY && os.cached_stability > b.cached_stability =>
            {
                Some((o, os))
            }
            Some((_, b))
                if !SUPPORT_HIGHEST_STABILITY
                    && os.cached_distance_from_ground < b.cached_distance_from_ground =>
            {
                Some((o, os))
            }
            keep => keep,
        };
    }
    best.map(|(o, _)| o)
}

/// The supports, or `None` when the entity counts as on the ground (grounded, held by its parent,
/// or not yet initialised: vanilla answers 1 for all).
fn supports_of(world: &World, e: Entity) -> Option<Vec<Support>> {
    let s = world.get::<Stability>(e)?;
    if s.grounded || parent_forces_full_stability(world, e) {
        return None;
    }
    s.supports.clone()
}

/// port: StabilityEntity.DistanceFromGround (`cached` false) and CachedDistanceFromGround (true:
/// the supports' cached distances instead of their own one-level look-ahead).
#[crate::probe::hit]
pub fn distance_from_ground(world: &World, e: Entity, ignore: Option<Entity>, cached: bool) -> i32 {
    let Some(supports) = supports_of(world, e) else {
        return 1;
    };
    let ignore = ignore.unwrap_or(e);
    let mut num = i32::MAX;
    for sup in supports {
        let Some(se) = support_entity(world, e, sup.link, ignore) else {
            continue;
        };
        let d = if cached {
            world
                .get::<Stability>(se)
                .map_or(i32::MAX, |s| s.cached_distance_from_ground)
        } else {
            distance_from_ground(world, se, Some(ignore), true)
        };
        if d != i32::MAX {
            num = num.min(d + 1);
        }
    }
    num
}

/// port: StabilityEntity.SupportValue (`cached` false) and CachedSupportValue (true). Mono sums
/// wide: `num += value * factor` narrows once per support.
#[crate::probe::hit]
pub fn support_value(world: &World, e: Entity, ignore: Option<Entity>, cached: bool) -> f32 {
    let Some(supports) = supports_of(world, e) else {
        return 1.0;
    };
    let ignore = ignore.unwrap_or(e);
    let mut num = 0.0f32;
    for sup in supports {
        let Some(se) = support_entity(world, e, sup.link, ignore) else {
            continue;
        };
        let v = if cached {
            world
                .get::<Stability>(se)
                .map_or(0.0, |s| s.cached_stability)
        } else {
            support_value(world, se, Some(ignore), true)
        };
        if v != 0.0 {
            num = (num as f64 + v as f64 * sup.factor as f64) as f32;
        }
    }
    num.clamp(0.0, 1.0)
}

/// port: StabilityEntity.StabilityCheck — recompute distance and support; on a change, wake the
/// entities it supports and check again; below `stability.collapse` re-check up to `strikes`
/// times, then `Kill(DestroyMode.Gib)`.
#[crate::probe::hit]
pub fn stability_check(world: &mut World, e: Entity) {
    let Some(s) = world.get::<Stability>(e) else {
        return;
    };
    let cv = world.resource::<ServerConfig>().stability.clone();
    if s.supports.is_none() {
        initialize_supports(world, e);
    }
    let num = distance_from_ground(world, e, None, false);
    let num3 = support_value(world, e, None, false);
    let Some(mut s) = world.get_mut::<Stability>(e) else {
        return;
    };
    let mut flag = false;
    if num != s.cached_distance_from_ground {
        s.cached_distance_from_ground = num;
        flag = !SUPPORT_HIGHEST_STABILITY;
    }
    if (s.cached_stability as f64 - num3 as f64).abs() > cv.accuracy as f64 {
        if cv.log_stability_updates {
            tracing::info!("[Stability] {e:?}: {} -> {num3}", s.cached_stability);
        }
        s.cached_stability = num3;
        flag = true;
    }
    let depth = s.update_depth;
    if flag {
        s.dirty = true;
    } else if s.dirty {
        s.dirty = false;
        world.entity_mut(e).insert(NetworkDirty);
    }
    if flag {
        update_connected_entities(world, e, depth);
        update_stability(world, e, depth + 1);
    }
    if num3 < cv.collapse {
        let strikes = world.get::<Stability>(e).map_or(0, |s| s.strikes);
        if strikes < cv.strikes {
            update_stability(world, e, depth + 1);
            if let Some(mut s) = world.get_mut::<Stability>(e) {
                s.strikes += 1;
            }
            return;
        }
        if cv.log_stability_death {
            tracing::info!(
                "Killing {e:?} due to low stability: {num3} < {}",
                cv.collapse
            );
        }
        crate::entity::kill::kill_mode(world, e, DestroyMode::GIB);
    } else if let Some(mut s) = world.get_mut::<Stability>(e) {
        s.strikes = 0;
    }
}

/// port: StabilityEntity.UpdateStability — queue a check (`StabilityCheckWorkQueue.ShouldAdd`:
/// `server.stability`, a live server entity).
#[crate::probe::hit]
pub fn update_stability(world: &mut World, e: Entity, depth: i32) {
    if !world.resource::<ServerConfig>().stability.enabled || world.get::<Networkable>(e).is_none()
    {
        return;
    }
    let Some(mut s) = world.get_mut::<Stability>(e) else {
        return;
    };
    s.update_depth = depth;
    world
        .get_resource_or_init::<super::queue::StabilityQueues>()
        .add_check(e);
}

/// port: StabilityEntity.UpdateConnectedEntities — the stability entities on its female links.
#[crate::probe::hit]
fn update_connected_entities(world: &mut World, e: Entity, depth: i32) {
    let Some(l) = world.get::<Links>(e) else {
        return;
    };
    let wake: Vec<Entity> = l
        .links
        .iter()
        .zip(l.def.sockets.iter())
        .filter(|(_, s)| s.female)
        .flat_map(|(link, _)| link.connections.iter().map(|&(o, _)| o))
        .collect();
    for o in wake {
        if world.get::<Stability>(o).is_some() {
            update_stability(world, o, depth + 1);
        }
    }
}
