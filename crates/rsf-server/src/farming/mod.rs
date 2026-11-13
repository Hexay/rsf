//! Farming on the server: rsf-farm's growables and planters (by net id) driven by the sim —
//! registration at ServerInit, the RunUpdate and rain invokes, the water-quality queue each
//! frame, kills; [`effects`] applies what the farm asks of the world. Docs:
//! docs/server/FARMING.md.

pub mod admin;
pub mod artificial;
mod convars;
mod effects;
mod env;
pub mod fertilizer;
pub mod parent;
pub mod pins;
pub mod rpc;
pub mod save;
pub mod static_planter;

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_farm::model::{Env, Farm, Growable as FarmGrowable, Planter};
use rsf_farm::props::Plants;

pub use convars::FarmConvars;
use crate::deployable::{Timer as DeployTimer, farm::Timer};
use crate::entity::invoke::{Invoke, schedule};
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::rand::{self, Draw, SiteRng};
use crate::sim::SimTime;

/// The draw site of every farm draw (vanilla's global `Random`).
const SITE: &str = "GrowableEntity";

#[derive(Resource)]
pub struct Farming(pub Farm);

/// A farm growable (`GrowableEntity`).
#[derive(Component, Debug, Clone, Copy)]
pub struct Growable;

/// Loads truth's plants.json (plants and heat sources); without it farming stays off (logged).
pub fn install(world: &mut World) {
    let path = world.resource::<crate::config::ServerConfig>().truth.join("plants.json");
    let json = std::fs::read_to_string(&path)
        .map_err(|e| format!("{}: {e}", path.display()))
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).map_err(|e| format!("{}: {e}", path.display())));
    match json.and_then(|v| Plants::parse(&v).map(|p| (p, v))) {
        Ok((p, v)) => {
            artificial::load(world, &v);
            static_planter::load(world, &v);
            install_plants(world, p);
        }
        Err(e) => tracing::warn!("farming off: {e} (run `task truth`)"),
    }
}

pub fn install_plants(world: &mut World, mut plants: Plants) {
    if let Some(prefabs) = world.get_resource::<crate::truth::Prefabs>() {
        for &id in plants.by_prefab.keys() {
            let Some(r) = prefabs.get(id).and_then(|p| p.components.random_items.as_ref()) else { continue };
            let chances = r.chances.iter().map(|c| (c.item.clone(), c.amount, c.chance)).collect();
            plants.dispensers.insert(id, rsf_farm::props::Dispenser { chances, only_award_one: r.only_award_one });
        }
    }
    let mut fm = Farm { plants: Arc::new(plants), ..Default::default() };
    if let Some(defs) = world.get_resource::<crate::truth::ItemDefinitions>() {
        fm.condition_items = defs.iter().filter(|d| d.max_condition.is_some()).map(|d| d.shortname.clone()).collect();
    }
    let mut r = rand::take(world, SITE);
    fm.rng.s = rand::UnityRandom::init_state(r.range_int(0, i32::MAX)).s;
    rand::put(world, SITE, r);
    world.insert_resource(Farming(fm));
    world.init_resource::<FarmConvars>();
}

/// Runs `f` on the farm with the world's clock, convars and Random, then applies its effects.
/// `None` when farming is off.
pub fn with_farm<R>(world: &mut World, f: impl FnOnce(&mut Farm, &mut dyn Env) -> R) -> Option<R> {
    let Farming(mut fm) = world.remove_resource::<Farming>()?;
    fm.time = world.resource::<SimTime>().seconds();
    fm.hour = crate::metabolism::tod::hour(world).unwrap_or(12.0);
    fm.is_night = crate::metabolism::sun::is_night(world);
    fm.conv = world.get_resource::<FarmConvars>().map(|c| c.0).unwrap_or_default();
    fm.loading_save = world.get_resource::<crate::stability::LoadingSave>().is_some();
    // Gotcha: inside rsf-io's frame (a sprinkler's DoSplash) the draws are lent to the graph; the
    // planter's splash draws nothing, so the farm keeps its own stream there
    let site = world.contains_resource::<rand::SimStreams>().then(|| rand::take(world, SITE));
    let own = fm.rng;
    if let Some(SiteRng::Unity(g)) = &site {
        fm.rng.s = g.s;
    }
    let out = f(&mut fm, &mut env::ServerEnv { world: &*world });
    match site {
        Some(SiteRng::Unity(mut g)) => {
            g.s = fm.rng.s;
            fm.rng = own;
            rand::put(world, SITE, SiteRng::Unity(g));
        }
        Some(sim) => rand::put(world, SITE, sim),
        None => {}
    }
    let fx = std::mem::take(&mut fm.effects);
    world.insert_resource(Farming(fm));
    effects::apply(world, fx);
    Some(out)
}

pub fn net_id(world: &World, e: Entity) -> Option<u64> {
    world.get::<Networkable>(e).map(|n| n.id.0)
}

pub fn entity_of(world: &World, id: u64) -> Option<Entity> {
    world.resource::<NetIndex>().0.get(&NetId(id)).copied()
}

/// port: GrowableEntity.ServerInit / PlanterBox.ServerInit — a growable or planter joins the
/// farm (a restored one with its saved state, `save::load_*`).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    let (Some(n), Some(fm)) = (world.get::<Networkable>(e), world.get_resource::<Farming>()) else { return };
    let (id, prefab) = (n.id.0, n.prefab_id);
    let pos = world.get::<Transform>(e).map_or([0.0; 3], |t| [t.position.x, t.position.y, t.position.z]);
    if fm.0.plants.get(prefab).is_some() {
        growable_init(world, e, id, prefab, pos);
        return;
    }
    let chain = world.resource::<crate::truth::Prefabs>().get(prefab).map(|p| (p.fields.base.soil_saturation_max, p.is("PlanterBoxStatic")));
    if let Some((Some(max), is_static)) = chain {
        with_farm(world, |fm, _| {
            fm.planters.insert(id, Planter::new(prefab, pos, max, is_static));
            rsf_farm::planter::setup_time_caches(fm, id);
        });
        save::load_planter(world, e, id);
        if is_static {
            static_planter::server_init(world, e);
        } else {
            schedule(world, e, Invoke::Deployable(DeployTimer::Farm(Timer::RainFactor)), 20.0);
        }
    }
}

fn growable_init(world: &mut World, e: Entity, id: u64, prefab: u32, mut pos: [f32; 3]) {
    let parent_e = crate::children::parent_of(world, e);
    let parent = parent_e.and_then(|p| net_id(world, p));
    // a restored child's transform is parent-local (`entity::saved`)
    if let Some(p) = parent_e.filter(|_| world.get::<crate::entity::saved::Restored>(e).is_some()) {
        let w = crate::parent::to_world(world, p, rsf_physics::v3(pos[0], pos[1], pos[2]));
        pos = [w.x, w.y, w.z];
    }
    let restored = save::saved_growable(world, e);
    // a restored plant keeps its saved health (`baseCombat`, already loaded)
    let health = restored.and(world.get::<crate::combat::hurt::Combat>(e)).map(|c| c.health);
    if let Some(p) = parent_e.filter(|_| restored.is_none()) {
        fertilizer::sync(world, p);
    }
    with_farm(world, |fm, env| {
        let mut g = FarmGrowable::new(prefab, pos, parent);
        if let Some(h) = health {
            g.health = h;
        }
        fm.growables.insert(id, g);
        if let Some(p) = parent.and_then(|p| fm.planters.get_mut(&p)) {
            p.children.push(id);
        }
        match restored {
            Some(saved) => rsf_farm::lifecycle::load(fm, env, id, saved),
            None => {
                if parent.is_some() {
                    rsf_farm::lifecycle::on_parent_changing(fm, env, id, parent);
                }
                rsf_farm::lifecycle::server_init(fm, env, id);
            }
        }
    });
    world.entity_mut(e).insert(Growable);
    let tick = planttick(world);
    schedule(world, e, Invoke::Deployable(DeployTimer::Farm(Timer::RunUpdate)), tick);
}

/// `GrowableEntity.ServerInit`: `base.health = 10f`.
pub const SEED_HEALTH: f32 = 10.0;

/// port: GrowableEntity.ReceiveInstanceData — the seed item's genes, current and previous.
#[crate::probe::hit]
pub fn receive_instance_data(world: &mut World, e: Entity, data: i32) {
    let Some(id) = net_id(world, e) else { return };
    with_farm(world, |fm, _| {
        let Some(g) = fm.growables.get_mut(&id) else { return };
        g.genes.decode(data);
        g.genes.decode_previous(data);
        fm.effects.push(rsf_farm::model::Effect::Dirty(id));
    });
}

/// port: GrowableEntity.OnDeployed's genes — the planter's `Farming_BetterGenes` modifier, when
/// set and the seed had no instance data, rolls `GenerateFavourableGenes(this, value)`
/// (SendNetworkUpdate).
#[crate::probe::hit]
pub fn on_deployed_genes(world: &mut World, e: Entity, player: Entity, had_instance_data: bool) {
    let kind = crate::truth::modifier_defs::Type::FARMING_BETTER_GENES;
    let value = world.get::<crate::modifiers::PlayerModifiers>(player).map_or(0.0, |m| m.get_value(kind, 0.0));
    let Some(id) = net_id(world, e).filter(|_| value != 0.0 && !had_instance_data) else { return };
    with_farm(world, |fm, _| {
        let Some(w) = fm.growables.contains_key(&id).then(|| fm.props(id).genes).flatten() else { return };
        let mut genes = fm.g(id).genes;
        genes.generate_favourable(&w, value, &mut fm.rng);
        fm.gm(id).genes = genes;
        fm.effects.push(rsf_farm::model::Effect::Dirty(id));
    });
    crate::deployable::ctx::update(world, e);
}

fn planttick(world: &World) -> f32 {
    world.get_resource::<FarmConvars>().map_or(60.0, |c| c.0.planttick)
}

/// port: GrowableEntity.RunUpdate on its `InvokeRandomized(planttick, planttick, planttick × 0.1)`
/// — the repeat's jitter is drawn first, as InvokeHandler draws it.
#[crate::probe::hit]
pub fn run_update(world: &mut World, e: Entity) {
    let Some(id) = net_id(world, e) else { return };
    let tick = planttick(world);
    let next = with_farm(world, |fm, env| {
        if !fm.growables.contains_key(&id) {
            return None;
        }
        let jitter = fm.rng.range(-tick * 0.1, tick * 0.1);
        rsf_farm::growth::run_update(fm, env, id);
        Some(tick + jitter)
    });
    if let Some(Some(next)) = next
        && world.get_entity(e).is_ok()
        && world.get::<Growable>(e).is_some()
    {
        let next = pins::next_delay(world, id, next);
        schedule(world, e, Invoke::Deployable(DeployTimer::Farm(Timer::RunUpdate)), next);
    }
}

/// port: PlanterBox.CalculateRainFactor on its `InvokeRandomized(20, 30, 15)`.
#[crate::probe::hit]
pub fn rain_factor(world: &mut World, e: Entity) {
    let Some(id) = net_id(world, e) else { return };
    let next = with_farm(world, |fm, env| {
        let jitter = fm.rng.range(-15.0, 15.0);
        rsf_farm::planter::calculate_rain_factor(fm, env, id);
        30.0 + jitter
    });
    if let Some(next) = next {
        schedule(world, e, Invoke::Deployable(DeployTimer::Farm(Timer::RainFactor)), next);
    }
}

/// `GrowableEntity.growableEntityUpdateQueue.RunQueue` (each frame; drained whole).
pub fn frame(world: &mut World) {
    if world.get_resource::<Farming>().is_some_and(|f| !f.0.queue.is_empty()) {
        with_farm(world, rsf_farm::planter::run_queue);
    }
}

/// A growable's health set from outside the farm (damage, `combat::hurt::set_health`) becomes
/// the farm's.
pub fn mirror_health(world: &mut World, e: Entity, health: f32) {
    if world.get::<Growable>(e).is_none() {
        return;
    }
    let Some(id) = net_id(world, e) else { return };
    if let Some(mut f) = world.get_resource_mut::<Farming>()
        && let Some(g) = f.0.growables.get_mut(&id)
    {
        g.set_health(health);
    }
}

/// `Kill` of a farm entity (`entity::kill`): it leaves the farm, its planter's children and
/// the quality queue.
pub fn on_kill(world: &mut World, e: Entity) {
    let Some(id) = net_id(world, e) else { return };
    let Some(mut f) = world.get_resource_mut::<Farming>() else { return };
    let fm = &mut f.0;
    if let Some(g) = fm.growables.remove(&id)
        && let Some(p) = g.parent.and_then(|p| fm.planters.get_mut(&p))
    {
        p.children.retain(|c| *c != id);
    }
    fm.planters.remove(&id);
    fm.queue.retain(|q| *q != id);
}
