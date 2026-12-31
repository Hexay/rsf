//! `SurveyCharge` (a `TimedExplosive`): after the blast, a dry charge on the terrain throws a few
//! pieces of its cell's ores and leaves a `SurveyCrater` (removed after 1800 s) — unless the cell
//! was surveyed under 10 s ago or a crater lies within 10 m. rsf-deploy `quarry::survey` holds
//! the deposit half.

use bevy_ecs::prelude::*;
use rsf_deploy::quarry::survey;
use rsf_physics::{Vec3 as PVec3, v3};

use super::deposit::{ResourceDeposits, get_or_create};
use crate::deployable::ctx;
use crate::entity::Transform;
use crate::entity::invoke::Invoke;
use crate::rand;

const SITE: &str = "SurveyCharge.Explode";
/// `GetGroundInfo(pos, out hit, 0.3f, 8388608)`: Terrain only.
const TERRAIN_MASK: i32 = 8_388_608;
/// `Vis.Entities<SurveyCrater>(pos, 10f, list, 1)`.
const CRATER_CLEARANCE: f32 = 10.0;
/// `SurveyCrater.ServerInit`: `Invoke(RemoveMe, 1800f)`.
const CRATER_LIFETIME: f32 = 1800.0;

fn is_type(world: &World, e: Entity, ty: &str) -> bool {
    ctx::prefab(world, e).is_some_and(|p| p.type_name == ty)
}

pub fn is_survey_charge(world: &World, e: Entity) -> bool {
    is_type(world, e, "SurveyCharge")
}

/// port: SurveyCrater.ServerInit — `Invoke(RemoveMe, 1800)` (RemoveMe = `Kill`).
#[crate::probe::hit]
pub fn crater_server_init(world: &mut World, e: Entity) {
    if is_type(world, e, "SurveyCrater") {
        crate::entity::invoke_lockstep::invoke(world, e, Invoke::Kill(crate::entity::invoke_lockstep::kill::SURVEY_CRATER), CRATER_LIFETIME);
    }
}

/// port: SurveyCharge.Explode — `TimedExplosive.Explode`, then the survey. No parent velocity
/// (`GetInheritedDropVelocity`): a survey charge never sticks (`canStick` false).
#[crate::probe::hit]
pub fn explode(world: &mut World, e: Entity) {
    let pos: PVec3 = world.get::<Transform>(e).map_or(PVec3::ZERO, |t| t.position.into());
    let crater = ctx::prefab(world, e).and_then(|p| p.io.as_ref()?.get("craterPrefab")?.as_str().map(str::to_owned));
    let charge = crate::plugins::stack_hooks::survey_charge(world, e);
    // before the blast: ours kills the charge at once, vanilla's still has its net id and triggers
    let wet = crate::item_physics::live_water::test(world, pos, true, true, Some(e));
    crate::weapons::explosive::explode(world, e);
    if wet {
        return;
    }
    let cell = get_or_create(world, [pos.x, pos.y, pos.z]);
    let now = crate::sim::realtime(world);
    let Some(mut deps) = world.get_resource_mut::<ResourceDeposits>() else { return };
    let Some(d) = deps.0.get_mut(&cell) else { return };
    if !survey::take_survey(d, now) {
        return;
    }
    let drops = survey::drops(d);
    let Some(ground) = crate::events::heli::places::ground_hit(world, pos, 0.3, TERRAIN_MASK) else { return };
    let near = crate::weapons::explosive::radius::vis_entities(world, pos, CRATER_CLEARANCE, 1);
    if near.iter().any(|&c| is_type(world, c, "SurveyCrater")) {
        return;
    }
    for &(itemid, n) in &drops {
        for _ in 0..n {
            throw_piece(world, charge.as_ref(), itemid, pos);
        }
    }
    if !drops.is_empty()
        && let Some(path) = crater
    {
        let at = crate::math::Vec3::new(ground.x, ground.y, ground.z);
        crate::events::spawn(world, &path, at);
    }
}

/// One `ItemManager.Create(type, 1)` dropped 1 m over the charge, thrown up within a 20° cone at
/// 5–10 m/s with a random rotation; then `SetAngularVelocity(Random.rotation.eulerAngles * 5)`.
fn throw_piece(world: &mut World, charge: Option<&rsf_plugins::EntityInfo>, itemid: i32, pos: PVec3) {
    let Some(mut item) = crate::gather::give::create(world, itemid, 1) else { return };
    crate::plugins::stack_hooks::survey_gather(world, charge, &mut item);
    let dir = crate::weapons::launcher::aim_cone_direction(world, 20.0, PVec3::UP);
    let speed = rand::range(world, SITE, 5.0, 10.0);
    let rot = rand::rotation(world, SITE);
    let at = crate::math::Vec3::new(pos.x, pos.y + 1.0, pos.z);
    let q = rsf_physics::quat(rot[0], rot[1], rot[2], rot[3]);
    crate::entity::world_item::drop_turned(world, item, at, v3(dir.x * speed, dir.y * speed, dir.z * speed), Some(q));
    // The spin only moves a PhysX body; the draws keep the stream in step.
    let _ = rand::rotation(world, SITE);
}
