//! `BatteringRam`'s swing after `SERVER_WantsAttack` (`siege::wants_attack`): the head's scan
//! 2 s in (`ScanEntities`, `CLIENT_AttackResult`), the impact 0.5 s later (`OnRamImpact`: damage,
//! the head's wear, effects). The recoil push is the rigidbody's (a replay's pinned poses).
//! See docs/server/VEHICLES.md § Siege engines.

use bevy_ecs::prelude::*;
use rsf_physics::{Quat, QueryFilter, Vec3};

use crate::base::flags::{self, BROKEN, RESERVED6, RESERVED7, RESERVED8};
use crate::combat::hit::HitInfo;
use crate::entity::Networkable;
use crate::entity::net_cached::with_query;
use crate::physics::Physics;
use crate::sim::SimTime;

const SCAN_DELAY: f32 = 2.0;
const IMPACT_DELAY: f32 = 0.5;
const RADIUS: f32 = 1.0;
const MASK: i32 = 1_210_286_337;
const LOS_MASK: i32 = 1_075_904_768;
/// `BatteringRam.maxBuildingBlockGrade` (Stone).
const MAX_BLOCK_GRADE: i32 = 2;
/// `BatteringRamHead.brokenHealthThreshold`.
const HEAD_BROKEN: f32 = 20.0;

/// The swing's pending invokes, with the driver at `SERVER_WantsAttack` and the scanned hits.
#[derive(Component, Debug, Clone, Default)]
pub struct RamSwing {
    scan_at: Option<(f32, Option<Entity>)>,
    unbusy_at: Option<f32>,
    impact_at: Option<(f32, Option<Entity>, Vec<Entity>)>,
}

/// `SERVER_WantsAttack`'s `Invoke(ScanEntities, SwingDelay(2))` and `Invoke(Busy off, timeBetweenFire)`.
pub fn start(world: &mut World, ram: Entity, driver: Entity, time_between_fire: f32) {
    let now = world.resource::<SimTime>().seconds();
    let s = RamSwing { scan_at: Some((now + SCAN_DELAY, Some(driver))), unbusy_at: Some(now + time_between_fire), ..Default::default() };
    world.entity_mut(ram).insert(s);
}

/// InvokeHandler.LateUpdate's slot (after the frame's scenario step): the due scans, `Busy`
/// resets and impacts, in net id order.
pub fn late_update(world: &mut World) {
    let now = world.resource::<SimTime>().seconds();
    let mut due: Vec<(u64, Entity)> = with_query::<(Entity, &Networkable, &RamSwing), (), _>(world, |q, w| q.iter(w).map(|(e, n, _)| (n.id.0, e)).collect());
    due.sort_unstable_by_key(|d| d.0);
    for (_, e) in due {
        let Some(mut s) = world.get::<RamSwing>(e).cloned() else { continue };
        if let Some((_, driver)) = s.scan_at.filter(|(at, _)| *at <= now) {
            s.scan_at = None;
            let hits = scan_entities(world, e, driver);
            s.impact_at = Some((now + IMPACT_DELAY, driver, hits));
        }
        if s.unbusy_at.is_some_and(|at| at <= now) {
            s.unbusy_at = None;
            flags::set(world, e, flags::BUSY, false);
        }
        if let Some((_, driver, hits)) = s.impact_at.take_if(|(at, ..)| *at <= now) {
            on_ram_impact(world, e, driver, &hits);
        }
        world.entity_mut(e).insert(s);
    }
}

/// `damagePoint`'s world position and forward (truth components.json `RamNodes`).
fn damage_point(world: &World, ram: Entity) -> (Vec3, Vec3) {
    let (root, q) = crate::entity::bounds::world_frame(world, ram);
    let pose = super::prefab(world, ram).and_then(|i| i.components.named_poses.iter().find(|(k, _)| k == "damagePoint").and_then(|(_, v)| v.first().copied()));
    let (p, r) = pose.unwrap_or((Vec3::ZERO, Quat::IDENTITY));
    (root + q.rotate(p), crate::math::unity::mul(q, r).rotate(rsf_physics::v3(0.0, 0.0, 1.0)))
}

fn head_of(world: &mut World, ram: Entity) -> Option<Entity> {
    super::engine::car::children(world, ram, "BatteringRamHead").first().copied()
}

/// port: BatteringRam.ScanEntities — `Vis.Entities` at the damage point filtered to what the head
/// reaches; else any other collider there counts as a hit. `CLIENT_AttackResult(hit, breaks)`.
#[crate::probe::hit]
fn scan_entities(world: &mut World, ram: Entity, driver: Option<Entity>) -> Vec<Entity> {
    let (dp, fwd) = damage_point(world, ram);
    let head = head_of(world, ram);
    let found = crate::weapons::explosive::radius::vis_entities(world, dp, RADIUS, MASK);
    let origin = dp - fwd * 0.5;
    let hits = filter_entities(world, found, ram, head, driver, origin);
    let mut hit = !hits.is_empty();
    if !hit {
        let own: Vec<u64> = [Some(ram), head].into_iter().flatten().filter_map(|e| world.get::<Networkable>(e).map(|n| n.id.0)).collect();
        let phys = world.resource::<Physics>();
        let mut cols = Vec::new();
        phys.world.overlap_sphere(dp, RADIUS, &QueryFilter::mask(MASK), &mut cols);
        hit = cols.into_iter().any(|c| phys.world.describe(c).is_none_or(|(_, owner)| !own.contains(&owner)));
    }
    let per_hit = super::prefab(world, ram).and_then(|p| p.fields.vehicle.as_ref()?.ram.as_ref().map(|r| r.head_damage_per_hit)).unwrap_or(20.0);
    let breaks = hit && head.is_some_and(|h| crate::combat::state::health(world, h) - per_hit <= HEAD_BROKEN);
    let id = world.resource::<crate::truth::StringPool>().get("CLIENT_AttackResult");
    crate::entity::rpc::rpc_to_group(world, ram, id, vec![u8::from(hit), u8::from(breaks)]);
    hits
}

/// port: BatteringRam.FilterEntities — not the driver, the ram or its head, and in
/// line of sight from behind the damage point to the entity's closest point.
/// port: BatteringRam.CanHeadReach
#[crate::probe::hit]
fn filter_entities(world: &World, found: Vec<Entity>, ram: Entity, head: Option<Entity>, driver: Option<Entity>, origin: Vec3) -> Vec<Entity> {
    let phys = world.resource::<Physics>();
    let mut out: Vec<Entity> = Vec::new();
    for e in found {
        if out.contains(&e) || Some(e) == driver || e == ram || Some(e) == head {
            continue;
        }
        let to = crate::entity::bounds::closest_point(world, e, origin);
        let ignore = world.get::<Networkable>(e).map(|n| n.id.0);
        if phys.game().line_of_sight(origin, to, LOS_MASK, 0.0, 0.0, ignore) {
            out.push(e);
        }
    }
    out
}

/// port: BatteringRam.OnRamImpact — damage and the head's wear when anything was scanned, then
/// the impact and hit effects. `SeismicSensor.Notify` and `AttackRecoilPush` are not modelled.
#[crate::probe::hit]
fn on_ram_impact(world: &mut World, ram: Entity, driver: Option<Entity>, hits: &[Entity]) {
    let (dp, fwd) = damage_point(world, ram);
    let fields = super::prefab(world, ram).and_then(|p| p.fields.vehicle.clone());
    let ram_fields = fields.as_ref().and_then(|v| v.ram.clone()).unwrap_or_default();
    if !hits.is_empty() {
        damage_entities(world, ram, hits, driver, &ram_fields.damage_types, dp);
        if let Some(head) = head_of(world, ram) {
            head_take_damage(world, ram, head, ram_fields.head_damage_per_hit);
        }
    }
    if let Some(fx) = ram_impact_effect(world, &fields, dp, fwd) {
        crate::combat::effects::run_at(world, &fx, dp, -fwd, 0);
    }
    if let Some(fx) = fields.as_ref().and_then(|v| v.effect("hitEffect").map(str::to_owned)) {
        crate::combat::effects::run_on(world, &fx, ram, 0, Vec3::ZERO, rsf_physics::v3(0.0, 1.0, 0.0), 0, 0);
    }
}

/// port: BatteringRam.DamageEntities — blocks above Stone are spared; each target's `OnAttacked`
/// with the driver as initiator. The vehicle impulse and collision FX are the rigidbody's.
#[crate::probe::hit]
fn damage_entities(world: &mut World, ram: Entity, hits: &[Entity], driver: Option<Entity>, damage: &[(usize, f32)], at: Vec3) {
    for &e in hits {
        if world.get_entity(e).is_err() || world.get::<crate::building::Block>(e).is_some_and(|b| b.grade > MAX_BLOCK_GRADE) {
            continue;
        }
        let closest = crate::entity::bounds::closest_point(world, e, at);
        let mut info = HitInfo { initiator: driver, weapon: Some(ram), point_start: at, hit_entity: Some(e), ..Default::default() };
        info.damage_types.add(damage);
        info.hit_position_world = closest;
        info.hit_normal_world = crate::math::unity::normalized_v(at - closest);
        info.point_end = closest;
        crate::melee::on_attacked(world, e, &mut info);
    }
}

/// port: BatteringRamHead.TakeDamage — at most down to 10 health, Blunt, no protection; below the
/// broken threshold head and ram are `Broken`. Then `UpdateDamageFlags` (OnHealthChanged).
#[crate::probe::hit]
fn head_take_damage(world: &mut World, ram: Entity, head: Entity, amount: f32) {
    let health = crate::combat::state::health(world, head);
    let amount = amount.min(health - 10.0);
    let at = world.get::<crate::entity::Transform>(head).map_or(Vec3::ZERO, |t| t.position.into());
    let mut info = HitInfo::new_damage(Some(head), head, crate::combat::damage::BLUNT, amount, at, Vec3::ZERO);
    info.use_protection = false;
    if let Some(dead) = crate::combat::structure::hurt(world, head, &mut info).killed(head) {
        crate::melee::on_died(world, dead, &info);
    }
    update_damage_flags(world, head);
    if crate::combat::state::health(world, head) <= HEAD_BROKEN {
        flags::set(world, ram, BROKEN, true);
        flags::set(world, head, BROKEN, true);
    }
}

/// port: BatteringRamHead.UpdateDamageFlags — `Reserved8` ≤ 10 %, `Reserved7` ≤ 50 %, `Reserved6` ≤ 75 %.
#[crate::probe::hit]
fn update_damage_flags(world: &mut World, head: Entity) {
    let max = crate::combat::health_port::max_health(world, head);
    let frac = if max > 0.0 { crate::combat::state::health(world, head) / max } else { 0.0 };
    let pick = if frac <= 0.1 { RESERVED8 } else if frac <= 0.5 { RESERVED7 } else if frac <= 0.75 { RESERVED6 } else { 0 };
    for f in [RESERVED6, RESERVED7, RESERVED8] {
        flags::set(world, head, f, f == pick);
    }
}

/// `rsf.dumpveh`'s ram part (tools/tap ScenarioInput.Ram): `r=headFlags:headHealth` (bits).
pub fn dump(world: &mut World, ram: Entity) -> String {
    match head_of(world, ram) {
        Some(h) => format!("r={}:0x{:08x}", flags::get(world, h), crate::combat::state::health(world, h).to_bits()),
        None => "r=-".into(),
    }
}

/// port: BatteringRam.GetRamImpactEffect — a 1 m sphere cast 0.2 m along the damage point's forward. `SphereCastNonAlloc`
/// also reports what the sphere touches at the start, so the ram's own colliders give a swing at nothing its effect.
/// TODO(exact): ours' colliders carry no PhysicMaterial names, so the per-material `impactEffects` never match and any
/// hit gives the default effect.
#[crate::probe::hit]
fn ram_impact_effect(world: &World, fields: &Option<crate::truth::vehicle::VehicleFields>, dp: Vec3, fwd: Vec3) -> Option<String> {
    let phys = world.resource::<Physics>();
    let mut touched = Vec::new();
    phys.world.overlap_sphere(dp, RADIUS, &QueryFilter::mask(MASK), &mut touched);
    if touched.is_empty() {
        phys.game().trace(dp, fwd, RADIUS, 0.2, MASK, None)?;
    }
    fields.as_ref()?.effect("defaultRamImpactEffect").map(str::to_owned)
}
