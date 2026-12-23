//! What a live server's restart starts again: per kind, the invoke vanilla's `ServerInit` / `PostServerLoad`
//! queues while the save loads, at vanilla's delay, and the saved states it clears there.

use bevy_ecs::prelude::{Entity, World};
use serde_json::{Value, json};

use super::harness::Harness;
use crate::base::flags::{LOCKED, ON, ON_FIRE, RESERVED1, RESERVED11};
use crate::deployable::{Timer, ctx, farm, traps};
use crate::entity::invoke::{Invoke, due_at};
use crate::entity::invoke_handler::{InvokeHandler, Key};
use crate::entity::{NetId, NetIndex, Networkable};
use crate::item::container_flags::IS_LOCKED;
use crate::loot::LootInventory;
use crate::math::Vec3;
use crate::sim::{Content, SimTime};
use crate::testing::synthetic_truth_files;

const SAM: u32 = 2_934_818_568;
const TURRET: u32 = 3_312_510_084;
const LANDMINE: u32 = 1_463_807_579;
const RESEARCH: u32 = 146_554_961;
const WORKBENCH: u32 = 2_561_955_800;
const CODE_LOCK: u32 = 3_518_824_735;
const CRATE: u32 = 1_314_849_795;
const FIREBALL: u32 = 3_550_347_674;
pub(super) const STASH: u32 = 2_568_831_788;
pub(super) const CAR: u32 = 3_730_875_555;

/// The stash's bounds and `server_trigger` (components.json).
fn stash_parts() -> Value {
    let bounds = json!({"center": {"x": 0.0, "y": 0.04, "z": 0.0}, "extents": {"x": 0.15, "y": 0.03, "z": 0.19}});
    let one = json!({"x": 1.0, "y": 1.0, "z": 1.0});
    let zero = json!({"x": 0.0, "y": 0.0, "z": 0.0});
    let id = json!({"w": 1.0, "x": 0.0, "y": 0.0, "z": 0.0});
    json!({"prefabID": STASH, "path": "Assets/Prefabs/Deployable/Small Stash/small_stash_deployed.prefab", "bounds": bounds, "$rootScale": one, "components": [{
        "$type": "TriggerStashPlayer", "$name": "server_trigger", "$path": "server_trigger", "$enabled": true, "$active": false,
        "$interestLayers": 131_072, "$layer": 18, "$lossyScale": one, "$position": zero, "$rotation": id,
        "$colliders": [{"$type": "SphereCollider", "center": zero, "enabled": true, "isTrigger": true, "lossyScale": one, "radius": 4.0, "rotation": id}],
    }]})
}

fn content() -> Content {
    let mut files = synthetic_truth_files();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    let mut add = |id: u32, path: &str, chain: &[&str], fields: Value| {
        e.push(json!({"prefabID": id, "path": path, "type": chain[0], "typeChain": chain, "fields": fields}));
    };
    const IO: [&str; 5] = ["ContainerIOEntity", "IOEntity", "DecayEntity", "BaseCombatEntity", "BaseEntity"];
    const BOX: [&str; 4] = ["StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"];
    let of = |t: &'static str, rest: &[&'static str]| [&[t], rest].concat();
    add(SAM, "assets/prefabs/npc/sam_site_turret/sam_static.prefab", &of("SamSite", &IO), json!({"startHealth": 1000.0, "staticRespawn": true}));
    add(TURRET, "assets/prefabs/npc/autoturret/autoturret_deployed.prefab", &of("AutoTurret", &IO), json!({"startHealth": 1000.0, "numSlots": 7}));
    add(LANDMINE, "assets/prefabs/deployable/landmine/landmine.prefab", &["Landmine", "BaseTrap", "DecayEntity", "BaseCombatEntity", "BaseEntity"], json!({"startHealth": 100.0}));
    add(RESEARCH, "assets/prefabs/deployable/research table/researchtable_deployed.prefab", &of("ResearchTable", &BOX), json!({"startHealth": 200.0, "inventorySlots": 2}));
    add(WORKBENCH, "assets/prefabs/deployable/tier 1 workbench/workbench1.deployed.prefab", &of("Workbench", &BOX), json!({"startHealth": 500.0, "inventorySlots": 12}));
    add(CODE_LOCK, "assets/prefabs/locks/keypad/lock.code.prefab", &["CodeLock", "BaseLock", "BaseEntity"], json!({}));
    add(CRATE, "assets/prefabs/npc/patrol helicopter/heli_crate.prefab", &of("LockedByEntCrate", &of("LootContainer", &BOX)), json!({"startHealth": 100.0, "inventorySlots": 6}));
    add(FIREBALL, "assets/bundled/prefabs/oilfireballsmall.prefab", &["FireBall", "BaseEntity"], json!({"lifeTimeMin": 3.0, "lifeTimeMax": 4.0}));
    add(STASH, "assets/prefabs/deployable/small stash/small_stash_deployed.prefab", &of("StashContainer", &BOX), json!({"startHealth": 150.0, "inventorySlots": 6, "uncoverRange": 2.0, "uncoverTime": 2.0}));
    const CAR_CHAIN: [&str; 7] = ["ModularCar", "BaseModularVehicle", "GroundVehicle", "BaseVehicle", "BaseMountable", "BaseCombatEntity", "BaseEntity"];
    add(CAR, "assets/content/vehicles/modularcar/2module_car_spawned.entity.prefab", &CAR_CHAIN, json!({"startHealth": 300.0}));
    let mut c: Value = serde_json::from_str(&files[2]).unwrap();
    c["prefabs"].as_array_mut().unwrap().push(stash_parts());
    files[2] = c.to_string();
    files[1] = Value::Array(e).to_string();
    Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() }
}

fn spawn(w: &mut World, prefab: u32) -> Entity {
    let e = crate::entity::spawn::spawn_prefab(w, prefab, Vec3::new(5.0, 1.0, 5.0), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    e
}

/// One entity of `prefab`, prepared, saved and loaded as a live server's boot does it.
pub(super) fn restarted(prefab: u32, prepare: impl FnOnce(&mut World, Entity)) -> (Harness, Entity) {
    let mut h = Harness::with_content(|_| {}, content());
    let w = h.sim.world_mut();
    let e = spawn(w, prefab);
    prepare(w, e);
    let id: NetId = w.get::<Networkable>(e).unwrap().id;
    let save = crate::world::sav::from_bytes(&crate::persist::write::to_bytes(w).0).unwrap();
    let mut h = Harness::with_content(|cfg| cfg.determ.start_follows = true, Content { save: Some(save), ..content() });
    crate::determinism::start::install_free(h.sim.world_mut());
    let e = h.sim.world().resource::<NetIndex>().0[&id];
    (h, e)
}

fn lock_inventory(w: &mut World, e: Entity) {
    w.get_mut::<LootInventory>(e).unwrap().0.flags |= IS_LOCKED;
}

fn inventory_locked(w: &World, e: Entity) -> bool {
    w.get::<LootInventory>(e).unwrap().0.flags & IS_LOCKED != 0
}

enum Clock {
    Handler(&'static str),
    Own(Timer),
}

/// `Invoke(method, delay)`, or a repeat, which the start list phases within its period.
enum Due {
    In(f32),
    Within(f32),
}

type Prepare = fn(&mut World, Entity);

#[test]
fn a_live_restart_queues_each_kinds_invoke() {
    use Clock::{Handler, Own};
    use Due::{In, Within};
    let none: Prepare = |_, _| {};
    let cases: [(&str, u32, Prepare, Clock, Due); 5] = [
        ("SamSite.TargetScan", SAM, none, Handler("SamSite.TargetScan"), Within(3.0)),
        ("SamSite.SelfHeal", SAM, |w, e| ctx::set(w, e, RESERVED1, true), Handler("SamSite.SelfHeal"), In(1200.0)),
        ("AutoTurret.ServerThink", TURRET, none, Handler("AutoTurret.ServerThink"), Within(0.2)),
        ("Landmine.Arm", LANDMINE, none, Own(Timer::Traps(traps::Timer::Arm)), In(1.5)),
        ("ResearchTable.ResearchAttemptFinished", RESEARCH, |w, e| ctx::set(w, e, ON, true), Own(Timer::Farm(farm::Timer::ResearchFinished)), In(10.0)),
    ];
    let mut wrong = Vec::new();
    for (name, prefab, prepare, clock, due) in cases {
        let (h, e) = restarted(prefab, prepare);
        let w = h.sim.world();
        let at = match clock {
            Handler(m) => w.resource::<InvokeHandler>().listed_all().find(|(a, _)| a.key == Key::named(e, m)).map(|(_, due)| due),
            Own(t) => due_at(w, e, Invoke::Deployable(t)).map(|at| at - w.resource::<SimTime>().seconds()),
        };
        let ok = match due {
            In(d) => at.is_some_and(|at| (at - d).abs() < 0.01),
            Within(period) => at.is_some_and(|at| (0.0..=period).contains(&at)),
        };
        if !ok {
            wrong.push(format!("{name}: {at:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_lockout_ends_with_a_restart() {
    let (h, e) = restarted(CODE_LOCK, |w, e| ctx::set(w, e, RESERVED11, true));
    assert!(!ctx::has(h.sim.world(), e, RESERVED11));
}

#[test]
fn a_bench_saved_working_gives_its_inventory_back() {
    let working: Prepare = |w, e| {
        ctx::set(w, e, ON, true);
        lock_inventory(w, e);
    };
    let (h, e) = restarted(WORKBENCH, working);
    assert!(!inventory_locked(h.sim.world(), e) && !ctx::has(h.sim.world(), e, ON), "Workbench: the experiment is dropped");
    let (mut h, e) = restarted(RESEARCH, working);
    assert!(!inventory_locked(h.sim.world(), e) && ctx::has(h.sim.world(), e, ON), "ResearchTable: unlocked, still researching");
    for _ in 0..110 {
        h.advance(std::time::Duration::from_millis(100));
    }
    assert!(!ctx::has(h.sim.world(), e, ON), "ResearchAttemptFinished ran");
}

/// A wreck's crate: its fireball is saved too and rolls its life again, and the crate opens once it is out.
#[test]
fn a_crate_saved_burning_opens_once_its_fire_is_out() {
    let (mut h, e) = restarted(CRATE, |w, e| {
        let fire = crate::weapons::fireball::spawn_on(w, FIREBALL, e);
        crate::events::heli::wreck::set_locking_ent(w, e, fire);
        assert!(fire.is_some() && ctx::has(w, e, LOCKED));
    });
    assert!(ctx::has(h.sim.world(), e, LOCKED) && ctx::has(h.sim.world(), e, ON_FIRE), "locked while the fire burns");
    // life at most 4 · 1.1 s, then the next Think
    for _ in 0..60 {
        h.advance(std::time::Duration::from_millis(100));
    }
    assert!(!ctx::has(h.sim.world(), e, LOCKED) && !ctx::has(h.sim.world(), e, ON_FIRE), "open once it is out");
}

/// `serverEntities.Find` misses: SetLockingEnt(null).
#[test]
fn a_crate_whose_locking_entity_is_not_in_the_save_opens() {
    let (h, e) = restarted(CRATE, |w, e| {
        let fire = spawn(w, LANDMINE);
        crate::events::heli::wreck::set_locking_ent(w, e, Some(fire));
        assert!(ctx::has(w, e, LOCKED));
        crate::persist::save_list::disable_saving(w, fire);
    });
    assert!(!ctx::has(h.sim.world(), e, LOCKED) && !ctx::has(h.sim.world(), e, ON_FIRE));
}
