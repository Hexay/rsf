//! One livestock animal's FSM as the window's opening mark left it: `herd_mind`'s FSM clock,
//! `Mind` and `owner.*` timers over the save's entity, entered into `herd_last`'s state. Every
//! -r3 animal is in `WaitForNavMesh` there (a loaded animal starts in it), so the entry replays
//! nothing but that state's enter.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_ai::agent::Agent;
use rsf_ai::fsm::Fsm;
use rsf_ai::livestock::{AgeStage, Livestock};
use rsf_ai::livestock_fsm::{self as lf, Mind};
use rsf_ai::timer::{TimeSince, TimeUntil};
use rsf_ai::vision::Sight;
use rsf_nav::NavMesh;
use serde_json::{Map, Value};

use super::super::host::Host;
use super::super::Parts;
use super::bodies::Bodies;
use super::host::{Ls, WorldRef};
use super::prefab::{LsPrefab, Own};
use super::records::{Start, bool_of, ent_of, f32_of, f64_of, v3_of};
use crate::entity::{Networkable, Transform};
use crate::rand::lend::Lent;

fn since(m: &Map<String, Value>, k: &str) -> TimeSince {
    TimeSince(f32_of(m, k).unwrap_or(0.0))
}

fn until(m: &Map<String, Value>, k: &str) -> TimeUntil {
    TimeUntil(f32_of(m, k).unwrap_or(0.0))
}

fn mind_of(m: &Map<String, Value>) -> Mind {
    Mind {
        consume_source: ent_of(m, "ConsumeSource"),
        mate_target: ent_of(m, "MateTarget"),
        mate_suitor: ent_of(m, "MateSuitor"),
        mate_request_expiry: until(m, "MateRequestExpiry"),
        mate_partner: ent_of(m, "MatePartner"),
        next_mate_search: until(m, "NextMateSearch"),
        next_companion_search: until(m, "NextCompanionSearch"),
        next_curious_follow: until(m, "NextCuriousFollow"),
        last_food_search_failed: since(m, "LastFoodSearchFailed"),
        startled_out_of_sleep: bool_of(m, "StartledOutOfSleep").unwrap_or(false),
        ..Mind::default()
    }
}

/// port: Rust.Ai.Gen2.LivestockAnimal.ServerInit — its clocks at `now` ([`Livestock::server_init_clocks`]),
/// each overwritten by a recorded one (a fresh FSM on a loaded animal records none).
#[crate::probe::hit]
fn owner_of(m: &Map<String, Value>, p: &LsPrefab, needs: Vec<f32>, now: f32) -> Livestock {
    let o = |k: &str| format!("owner.{k}");
    let mut l = Livestock { params: p.owner_params(), needs, ..Livestock::default() };
    l.server_init_clocks(now);
    let clock = |k: &str, init: TimeSince| f32_of(m, &o(k)).map_or(init, TimeSince);
    l.is_male = bool_of(m, &o("<IsMale>k__BackingField")).unwrap_or(false);
    l.age = if m.get(&o("Age")).and_then(Value::as_i64) == Some(0) { AgeStage::Infant } else { AgeStage::Adult };
    l.is_curious = bool_of(m, &o("<IsCurious>k__BackingField")).unwrap_or(false);
    l.decay_started = bool_of(m, &o("<DecayStarted>k__BackingField")).unwrap_or(false);
    l.startled = bool_of(m, &o("startled")).unwrap_or(false);
    l.finding_its_feet = bool_of(m, &o("findingItsFeet")).unwrap_or(false);
    l.pose_held_for = clock("poseHeldFor", l.pose_held_for);
    l.on_its_feet_in = until(m, &o("onItsFeetIn"));
    l.head_coming_up_for = clock("headComingUpFor", l.head_coming_up_for);
    l.last_loud_noise = clock("lastLoudNoise", l.last_loud_noise);
    l.last_aggression = clock("lastAggression", l.last_aggression);
    l.last_herd_distress = clock("lastHerdDistress", l.last_herd_distress);
    l.home_position = v3_of(m, &o("homePosition")).unwrap_or_default();
    l.herd.mother = ent_of(m, &o("Mother"));
    l
}

/// Pin: the needs as vanilla's recorded `TickNeeds` moved them (clocks::needs) until the needs
/// queue is ported with the FSM's flags.
pub fn needs_of(world: &World, e: Entity) -> Vec<f32> {
    crate::clocks::needs(world, e).into_iter().map(|(v, _)| v).collect()
}

fn bounds_of(world: &World, prefab_id: u32) -> ([f32; 3], [f32; 3]) {
    let b = world.resource::<crate::truth::Prefabs>().get(prefab_id).and_then(|p| p.bounds);
    b.map_or(([0.0; 3], [0.0; 3]), |b| ([b.center.x, b.center.y, b.center.z], [b.extents.x, b.extents.y, b.extents.z]))
}

/// The animal's own recorded calls after its mark (records.rs `calls`), alone in a scratch world
/// (`rand::value` works there as in the world).
pub fn lent_draws(world: &World, id: u64, start: &Start, calls: &[(f64, String, [u32; 8])]) -> Lent {
    let mut by_site: HashMap<String, Vec<[u32; 8]>> = HashMap::new();
    for (_, site, s) in calls.iter().filter(|c| c.0 > start.t) {
        by_site.entry(site.clone()).or_default().push(*s);
    }
    let tags = by_site.iter().map(|(k, v)| (k.clone(), vec![id; v.len()])).collect();
    let mut w = World::new();
    w.insert_resource(crate::rand::Draws::tagged(by_site, &tags).tagged_copy(id));
    w.insert_resource(crate::rand::SimStreams::default());
    w.insert_resource(*world.resource::<crate::sim::SimTime>());
    Lent(w)
}

/// `e`'s host and FSM from `start`; `own`: its prefab's own values over its class record's
/// `prefab`; `nav_ready_at`: the navmesh-ready pin.
#[allow(clippy::too_many_arguments)]
pub fn build(world: &World, e: Entity, prefab: Arc<LsPrefab>, own: Option<&Own>, start: &Start, calls: &[(f64, String, [u32; 8])], nav: &mut Option<NavMesh>, nav_ready_at: f64) -> Option<(Fsm<Ls>, Ls)> {
    let (n, tf) = (world.get::<Networkable>(e)?, world.get::<Transform>(e)?);
    let (id, prefab_id) = (n.id.0, n.prefab_id);
    let q = crate::math::unity::euler(rsf_physics::v3(tf.rotation.x, tf.rotation.y, tf.rotation.z));
    let pose = ([tf.position.x, tf.position.y, tf.position.z], [q.x, q.y, q.z, q.w]);
    let prefab = own.map_or_else(|| prefab.clone(), |o| Arc::new(prefab.with_own(o)));
    let gen2 = prefab.gen2.clone();
    let agent = match (nav.as_mut(), gen2.agent.clone()) {
        (Some(nav), Some(mut p)) => {
            if let Some(o) = own {
                p.speeds = o.speeds;
            }
            Some(Agent::loaded(nav, p, pose.0, pose.1))
        }
        _ => None,
    };
    if agent.as_ref().is_some_and(|g| g.current_poly() == 0) {
        tracing::debug!(target: "rsf_server::validate", "livestock {id}: no navmesh within 10 m of its pose; its agent can't move (the window's navmesh lacks that tile)");
    }
    let mut sight = Sight { params: gen2.sight.clone(), ..Sight::default() };
    // the mark's SenseComponent clock (nextRefreshTime, LastTickTime), as brain/restore.rs `seed`
    if let Some([next, last]) = start.last.get("sense").and_then(Value::as_array).and_then(|s| Some([s.first()?.as_u64()?, s.get(1)?.as_u64()?])) {
        sight.next_refresh = f64::from_bits(next);
        sight.last_tick = Some(f64::from_bits(last));
    }
    let parts = Parts {
        senses: gen2.senses.clone(),
        detect: gen2.detect.clone(),
        encounter: Default::default(),
        prefab: gen2,
        bodies: Default::default(),
        agent,
        sight,
        bite_at: None,
        death_hit: None,
        corpse: None,
        ragdoll_at: None,
        clips: Vec::new(),
        current: None,
        critter: None,
        nav_ready_at: None,
        entry_pins: Default::default(),
    };
    let now = f64::from(start.at);
    let h = Host {
        parts,
        nav: None,
        layers: None,
        rand: lent_draws(world, id, start, calls),
        forced: None,
        set_depth: 0,
        now,
        dt: 0.0,
        smooth_dt: 0.0,
        health: 1.0,
        pose,
        transform_position: pose.0,
        target: None,
        bite_now: false,
        ragdoll_now: false,
        sends: Vec::new(),
        flags: Vec::new(),
        close_connections: None,
        last_attacked: 0.0,
        state_pause: false,
        target_mounted: false,
        montage_invokes: Vec::new(),
        heal: false,
        ai_move: crate::npc::ai_move(world),
        height: world.resource::<crate::world::WorldInfo>().height.clone(),
        swimming: false,
    };
    let needs = needs_of(world, e);
    let (mut fsm, handles) = lf::graph::build::<Ls>(prefab.flag("patrol.enabled").unwrap_or(false), prefab.transition_fields());
    lf::graph::name_states(&mut fsm, |field| prefab.name(field));
    let mut ls = Ls {
        h,
        b: Some(Box::new(Bodies::of(&prefab))),
        mind: mind_of(&start.mind),
        own: owner_of(&start.mind, &prefab, needs, start.at),
        flags: crate::base::flags::get(world, e) as u32,
        flag_changes: Vec::new(),
        id,
        entity: e,
        prefab_id,
        herd: Vec::new(),
        bodies: Vec::new(),
        bounds: bounds_of(world, prefab_id),
        handles,
        cur: None,
        names: fsm.states.iter().map(|s| s.name.clone()).collect(),
        nav_ready_at,
        entered: Vec::new(),
        grazes: Vec::new(),
        drinks: Vec::new(),
        unported: Vec::new(),
        anim: None,
        hit: None,
        fam: crate::livestock::familiarity::Familiarity::loaded(&[]),
        credits: Vec::new(),
        adopted: None,
        sensed_calls: Vec::new(),
        ai: None,
        w: WorldRef::none(),
    };
    let state = start.last.get("state").and_then(Value::as_str).unwrap_or("WaitForNavMesh");
    let Some(sid) = fsm.find(state) else {
        tracing::warn!("rsf.livestock.shadow: {id} no state {state}");
        return None;
    };
    ls.h.now = start.last.get("tt").and_then(Value::as_u64).map_or(now, |b| f64::from(f32::from_bits(b as u32)));
    if start.mind.is_empty() {
        crate::livestock::record::load_owner(world, e, &mut ls.own);
    }
    ls.begin(world);
    ls.tick_frailty();
    ls.h.nav = nav.take();
    fsm.set_state(&mut ls, sid, (), None);
    *nav = ls.h.nav.take();
    ls.end();
    ls.h.now = now;
    ls.entered.clear();
    fsm.last_tick = f64_of(&start.mind, "_lastTickTime");
    if let Some(t) = f64_of(&start.mind, "nextRefreshTime") {
        fsm.next_refresh = t;
    }
    Some((fsm, ls))
}
