//! Danger and no-go zones (`PatrolHelicopterAI.DangerZone`, `use_danger_zones` on): player damage
//! scores a 20 m zone at the attacker; a zone outside a crash-site monument reaching 35 % of the
//! heli's start health becomes a 250 m no-go zone and the heli flees. Zones are world-space: an
//! attacker's parent entity (a zone that moves with it) is not ported.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3 as PVec3, v3};

use super::flight::distance;
use super::{PatrolHeli, places, realtime};

/// `flee_damage_percentage`
const FLEE_DAMAGE_PERCENTAGE: f32 = 0.35;

/// `DangerZone`
#[derive(Debug, Clone, Copy)]
pub struct Zone {
    id: u32,
    pub centre: PVec3,
    pub radius: f32,
    pub score: f32,
    pub last_active: f32,
    pub in_monument: bool,
}

impl Zone {
    /// `IsPointInside`
    fn inside(&self, p: PVec3) -> bool {
        distance(p, self.centre) <= self.radius
    }

    /// `IsStale`
    fn stale(&self, now: f32) -> bool {
        now - self.last_active > 5.0
    }

    /// `Score += x` (the setter stamps `lastActiveTime`).
    fn add(&mut self, x: f32, now: f32) {
        self.score += x;
        self.last_active = now;
    }
}

/// `dangerZones`, `noGoZones`, `leastActiveZone` (its id and last active time: vanilla keeps the
/// object, so a removed zone still compares).
#[derive(Debug, Clone, Default)]
pub struct Zones {
    pub danger: Vec<Zone>,
    pub no_go: Vec<Zone>,
    least_active: Option<(u32, f32)>,
    next_id: u32,
}

/// A weakspot hit's scale: `(body MaxHealth, healthFractionOnDestroyed, maxHealth)`.
pub type Weak = (f32, f32, f32);

/// port: PatrolHelicopterAI.IsInNoGoZone
#[crate::probe::hit]
pub fn in_no_go(h: &PatrolHeli, position: PVec3) -> bool {
    h.zones.no_go.iter().any(|z| z.inside(position))
}

/// port: PatrolHelicopterAI.IsInDangerZone — the last zone containing `p`.
#[crate::probe::hit]
pub fn in_danger(h: &PatrolHeli, p: PVec3) -> Option<Zone> {
    h.zones.danger.iter().rev().find(|z| z.inside(p)).copied()
}

/// port: PatrolHelicopterAI.MakeZone
#[crate::probe::hit]
fn make_zone(world: &World, h: &mut PatrolHeli, position: PVec3, damage: f32) {
    let z = &mut h.zones;
    z.next_id += 1;
    let mut zone = Zone { id: z.next_id, centre: position, radius: 20.0, score: 0.0, last_active: 0.0, in_monument: places::inside_monument(world, position) };
    zone.add(damage, realtime(world));
    z.danger.push(zone);
}

/// port: PatrolHelicopterAI.UpdateDangerZones — a weakspot hit scores what destroying it would
/// cost the body. Returns whether a no-go zone was added (the caller runs `NoGoZoneAdded`).
#[crate::probe::hit]
pub fn update_danger_zones(world: &World, h: &mut PatrolHeli, position: PVec3, damage: f32, weak: Option<Weak>) -> bool {
    if in_no_go(h, position) {
        return false;
    }
    let num = weak.map_or(damage, |(body, frac, max)| (f64::from(body * frac) * (f64::from(damage) / f64::from(max))) as f32);
    if h.zones.danger.is_empty() {
        make_zone(world, h, position, num);
        return false;
    }
    let now = realtime(world);
    for i in (0..h.zones.danger.len()).rev() {
        let zone = h.zones.danger[i];
        if zone.stale(now) {
            h.zones.danger.remove(i);
        } else if zone.inside(position) {
            if h.zones.least_active.is_none_or(|(_, t)| zone.last_active < t) {
                h.zones.least_active = Some((zone.id, zone.last_active));
            }
            h.zones.danger[i].add(num, now);
            if let Some(l) = h.zones.least_active.as_mut().filter(|l| l.0 == zone.id) {
                l.1 = now;
            }
            return update_no_go(world, h, i);
        }
    }
    if h.zones.danger.len() + 1 > 20 {
        let least = h.zones.least_active.and_then(|(id, _)| h.zones.danger.iter().position(|z| z.id == id));
        h.zones.danger.remove(least.unwrap_or(0));
    }
    make_zone(world, h, position, num);
    false
}

/// port: PatrolHelicopterAI.UpdateNoGoZones — the zone at `i` becomes a 250 m no-go zone.
#[crate::probe::hit]
fn update_no_go(world: &World, h: &mut PatrolHeli, i: usize) -> bool {
    let zone = h.zones.danger[i];
    let start = start_health(world);
    if zone.in_monument || zone.score < start * FLEE_DAMAGE_PERCENTAGE {
        return false;
    }
    let mut zone = h.zones.danger.remove(i);
    zone.radius = 250.0;
    h.zones.no_go.push(zone);
    true
}

/// The heli's `startHealth`.
pub fn start_health(world: &World) -> f32 {
    let p = world.resource::<crate::truth::Prefabs>();
    p.id_of("assets/prefabs/npc/patrol helicopter/patrolhelicopter.prefab").and_then(|id| p.get(id)).and_then(|i| i.start_health).unwrap_or(10000.0)
}

/// port: PatrolHelicopterAI.FindTargetWithZones — the target in the highest-scoring danger zone
/// (outside no-go zones), 20 m above it.
#[crate::probe::hit]
pub fn find_target_with_zones(world: &World, h: &PatrolHeli) -> Option<PVec3> {
    let mut best: Option<(usize, f32)> = None;
    for (i, t) in h.targets.iter().enumerate() {
        let p = crate::entity::bounds::position(world, t.ply).unwrap_or_default();
        let Some(z) = in_danger(h, p).filter(|_| !in_no_go(h, p)) else { continue };
        if z.score > best.map_or(0.0, |b| b.1) {
            best = Some((i, z.score));
        }
    }
    let (i, _) = best?;
    Some(crate::entity::bounds::position(world, h.targets[i].ply).unwrap_or_default() + v3(0.0, 20.0, 0.0))
}
