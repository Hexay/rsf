//! Vanilla's fills of 4250/7's twelve sidings (out/exact-more-43/rail43.sh: each call's Random.state, each try's pose) done
//! again by ours over the real colliders: every draw, siding, pose and "is there room" must be vanilla's.

use std::path::Path;

use bevy_ecs::prelude::*;
use serde_json::Value;

use super::player_water::OUT;
use super::train_space::boot_with;
use crate::entity::Networkable;
use crate::entity::invoke::{Invoke, due_at};
use crate::math::Vec3;
use crate::populate::Spawner;
use crate::populate::env::{Env, Live};
use crate::rand::unity::UnityRandom;
use crate::spawn::population::{Population, SpawnDecision};
use crate::spawn::siding_pop::{get_spawn_pos_override, random_point};
use crate::spawn::{HandlerSettings, Quat, SpawnContext, SpawnConvars, SpawnRng, SpawnWorld};
use crate::truth::Prefabs;
use crate::truth::trains::TrainTracks;

const RUN: &str = "truth-stage/exact-more-43/v43-rail/tap/probe.jsonl";
const MAP: &str = "truth-stage/exact-more-43/v43-dump/proceduralmap.4250.7.289.map";

struct Draws(UnityRandom);

impl SpawnRng for Draws {
    fn value(&mut self) -> f32 {
        self.0.value()
    }
    fn range_f(&mut self, min: f32, max: f32) -> f32 {
        self.0.range(min, max)
    }
    fn range_i(&mut self, min: i32, max: i32) -> i32 {
        self.0.range_int(min, max)
    }
}

fn state(r: &Value, when: &str) -> [u32; 4] {
    serde_json::from_value(r[when]["rng"].clone()).unwrap()
}

fn bits(v: &Value) -> Vec<u32> {
    v.as_array().unwrap().iter().map(|x| u32::from_str_radix(&x.as_str().unwrap()[2..], 16).unwrap()).collect()
}

fn pose(p: Vec3, q: Quat) -> (Vec<u32>, Vec<u32>) {
    ([p.x, p.y, p.z].map(f32::to_bits).to_vec(), [q.x, q.y, q.z, q.w].map(f32::to_bits).to_vec())
}

fn cars(w: &mut World) -> Vec<(Entity, String)> {
    let mut q = w.query::<(Entity, &Networkable)>();
    let all: Vec<(Entity, u32)> = q.iter(w).map(|(e, n)| (e, n.prefab_id)).collect();
    let prefabs = w.resource::<Prefabs>();
    let above = |id: u32| prefabs.get(id).filter(|i| i.is("TrainCar") && !i.path.contains("workcart.entity")).map(|i| i.path.rsplit('/').next().unwrap_or_default().to_owned());
    all.into_iter().filter_map(|(e, id)| Some((e, above(id)?))).collect()
}

/// Spawns vanilla's car where vanilla did.
fn spawn(w: &mut World, prefab: u32, pos: Vec3, rot: Quat) {
    let e = crate::entity::spawn::create_entity_rotated(w, prefab, pos, rot.into()).unwrap();
    assert!(due_at(w, e, Invoke::KillMessage).is_none(), "{} has no room at {pos:?}", w.resource::<Prefabs>().get(prefab).unwrap().path);
}

#[test]
#[ignore = "needs out/truth-stage/exact-more-43 (RSF_STAGED_TRUTH: a truth folder with trainprefabs.json) and out/physics/26139947"]
fn the_sidings_fills_are_vanillas() {
    let mut sim = boot_with(MAP, |c| {
        if let Some(t) = std::env::var_os("RSF_STAGED_TRUTH") {
            c.truth = t.into();
        }
    });
    let w = sim.world_mut();
    assert_eq!(w.resource::<TrainTracks>().sidings.len(), 12);
    let own = cars(w);
    println!("ours' own fill: {} cars", own.len());
    for (e, _) in own {
        crate::entity::kill::kill(w, e);
    }
    let mut pop: Population = w.resource::<Spawner>().handler.populations.iter().find(|p| p.def.is_rail()).unwrap().clone();
    let (phys, layers) = (w.resource::<crate::physics::Physics>().clone(), w.resource::<Spawner>().layers().clone());
    let (handler, convars) = (HandlerSettings::default(), SpawnConvars::default());

    let text = std::fs::read_to_string(Path::new(OUT).join(RUN)).unwrap();
    let mut calls: Vec<Value> = text.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    calls.sort_by_key(|c| c["seq"].as_u64());
    let name = |c: &Value| c["fn"].as_str().unwrap().rsplit('.').next().unwrap().to_owned();
    let prefab = |w: &World, c: &Value| {
        let v = &c["v"];
        w.resource::<Prefabs>().id_of(v["prefab.Name"].as_str().or(v["trainCar.PrefabName"].as_str()).unwrap()).unwrap()
    };
    let world = std::cell::RefCell::new(w);
    let env = Env { phys: &phys, layers: &layers, live: Some(&world as &dyn Live) };
    let (mut whole, mut overrides, mut tries, mut made) = (0, 0, 0, 0);
    let mut i = 0;
    while i < calls.len() {
        let c = &calls[i];
        let at = format!("call {}", c["seq"]);
        let next_is_spawn = calls.get(i + 1).is_some_and(|n| name(n) == "Validate");
        i += 1;
        match name(c).as_str() {
            // the first one's density draws and its spawns' are not followed; its calls are, one by one
            "SubFill" if c["v"]["initialSpawn"] == true => {}
            "SubFill" => {
                let inner = calls[i..].iter().take_while(|n| name(n) != "SubFill").count();
                let theirs: Vec<&Value> = calls[i..i + inner].iter().filter(|n| name(n) == "Validate").collect();
                let mut rng = Draws(UnityRandom::from_state(state(c, "pre")));
                let mut ctx = SpawnContext { world: &env, rng: &mut rng, handler: &handler, convars: &convars, players: 0 };
                let mut ours: Vec<SpawnDecision> = Vec::new();
                pop.rail_sub_fill(&mut ctx, c["v"]["numToFill"].as_i64().unwrap() as i32, false, &mut |d| {
                    ours.push(d.clone());
                    spawn(&mut world.borrow_mut(), d.prefab_id, d.position, d.rotation);
                    true
                });
                let ours: Vec<_> = ours.iter().map(|d| (d.prefab_id, pose(d.position, d.rotation))).collect();
                let theirs: Vec<_> = theirs.iter().map(|t| (prefab(&world.borrow(), t), (bits(&t["v"]["pos"]), bits(&t["v"]["rot"])))).collect();
                assert_eq!(ours, theirs, "{at}");
                if theirs.is_empty() {
                    assert_eq!(rng.0.s, state(c, "post"), "{at}");
                }
                whole += 1;
                i += inner;
            }
            "GetSpawnPosOverride" => {
                let id = prefab(&world.borrow(), c);
                let car = pop.cars[pop.prefabs.iter().position(|p| p.id == id).unwrap()];
                let mut rng = Draws(UnityRandom::from_state(state(c, "pre")));
                let ours = get_spawn_pos_override(&mut SpawnContext { world: &env, rng: &mut rng, handler: &handler, convars: &convars, players: 0 }, car);
                let inner = calls[i..].iter().take_while(|n| name(n) == "TryGetRandomPointOnSpline" && n["depth"] == 2).count();
                let spawned = calls.get(i + inner).is_some_and(|n| name(n) == "Validate");
                let theirs = spawned.then(|| (bits(&c["out"]["newPos"]), bits(&c["out"]["newRot"])));
                assert_eq!(ours.map(|(p, q)| pose(p, q)), theirs, "{at} after {inner} tries");
                assert_eq!(rng.0.s, state(c, "post"), "{at}");
                overrides += 1;
                tries += inner;
                i += inner;
            }
            "TryGetRandomPointOnSpline" => {
                let id = prefab(&world.borrow(), c);
                let car = pop.cars[pop.prefabs.iter().position(|p| p.id == id).unwrap()].unwrap();
                let rail = c["v"]["spline"]["spline"].as_str().unwrap();
                let siding = {
                    let w = world.borrow();
                    let t = w.resource::<TrainTracks>();
                    t.sidings.iter().position(|s| t.splines[*s].path == rail).unwrap()
                };
                let sidings = env.sidings();
                assert!(!sidings[siding].has_engine, "{at}: the engines' pass skips a siding with one");
                let mut rng = Draws(UnityRandom::from_state(state(c, "pre")));
                let ours = random_point(&mut SpawnContext { world: &env, rng: &mut rng, handler: &handler, convars: &convars, players: 0 }, siding, sidings[siding].length, car);
                let theirs = next_is_spawn.then(|| (bits(&c["out"]["pos"]), bits(&c["out"]["rot"])));
                assert_eq!(ours.map(|(p, q)| pose(p, q)), theirs, "{at}");
                assert_eq!(rng.0.s, state(c, "post"), "{at}");
                tries += 1;
            }
            _ => {
                let id = prefab(&world.borrow(), c);
                let (p, q) = (bits(&c["v"]["pos"]), bits(&c["v"]["rot"]));
                let f = |b: u32| f32::from_bits(b);
                spawn(&mut world.borrow_mut(), id, Vec3::new(f(p[0]), f(p[1]), f(p[2])), Quat { x: f(q[0]), y: f(q[1]), z: f(q[2]), w: f(q[3]) });
                made += 1;
            }
        }
    }
    println!("{whole} whole fills, {overrides} overrides, {tries} tries, {made} cars spawned");
    assert_eq!((whole, overrides, made), (2, 43, 45));
}
