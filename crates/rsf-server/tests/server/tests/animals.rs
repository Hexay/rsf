//! Animals (`crate::animal`) on the damage fixture: a pinned bite lands on the player through
//! `BasePlayer.OnAttacked`; an animal hurt to death drops its corpse, dies 0.5 s later, and the
//! corpse gives its dispenser's resources until it is gibbed; a brained one drops it from its
//! FSM's `State_Dead`.

use bevy_ecs::prelude::Entity;
use rsf_net::Packet;
use serde_json::{Value, json};

use super::damage_fixture::{Fight, player, truth_files};
use super::harness::{A_ID, packets};
use crate::animal::corpse::AnimalCorpse;
use crate::animal::pins::BitePin;
use crate::combat::hit::HitInfo;
use crate::combat::{damage, hurt::Combat};
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::gather::dispenser::Dispenser;
use crate::math::Vec3;
use crate::sim::Content;
use crate::truth::StringPool;

pub(super) const BEAR: u32 = 1_799_741_974;
const BEAR_CORPSE: u32 = 4_102_891_990;
const PANTHER: u32 = 0x7300_0010;

pub(super) fn content() -> Content {
    let mut files = truth_files();
    let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
    pool["byName"]["rpc_playnpcattackimpactsound"] = json!(0x7300_0011);
    pool["byName"]["rpc_dopush"] = json!(0x7300_0012);
    files[0] = pool.to_string();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(json!({"prefabID": BEAR, "path": "assets/rust.ai/agents/bear/bear.prefab", "type": "Bear",
        "typeChain": ["Bear", "BaseNPC2", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 30.0, "sendsHitNotification": true}}));
    e.push(json!({"prefabID": PANTHER, "path": "assets/test/panther.prefab", "type": "Panther",
        "typeChain": ["Panther", "BaseNPC2", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 30.0}}));
    e.push(json!({"prefabID": BEAR_CORPSE, "path": "assets/rust.ai/agents/bear/bear.corpse.prefab",
        "type": "BaseCorpse", "typeChain": ["BaseCorpse", "BaseCombatEntity", "BaseEntity"],
        "fields": {"startHealth": 100.0}}));
    files[1] = Value::Array(e).to_string();
    let mut c: Value = serde_json::from_str(&files[2]).unwrap();
    c["prefabs"].as_array_mut().unwrap().push(json!({"prefabID": BEAR_CORPSE,
        "bounds": {"center": {"x": 0.0, "y": 0.0, "z": 0.0}, "extents": {"x": 3.0, "y": 3.0, "z": 3.0}},
        "components": [{"$type": "ResourceDispenser", "$path": "", "gatherType": "Flesh",
            "containedItems": [{"amount": 100.0, "itemDef": "item:wood"}], "finishBonus": [],
            "maxDestroyFractionForFinishBonus": 0.2, "forceFullFinishBonus": false}]}));
    files[2] = c.to_string();
    let mut truth = crate::truth::parse(&files).unwrap();
    truth.prefabs.corpses.insert(BEAR, Some(BEAR_CORPSE));
    Content {
        truth,
        ..Default::default()
    }
}

fn bear(f: &mut Fight) -> (Entity, u64) {
    animal(f, BEAR)
}

pub(super) fn animal(f: &mut Fight, prefab: u32) -> (Entity, u64) {
    let at = Vec3::new(f.a_pos.x + 2.0, f.a_pos.y, f.a_pos.z);
    let w = f.h.sim.world_mut();
    let e = crate::entity::spawn::spawn_prefab(w, prefab, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    (e, w.get::<Networkable>(e).unwrap().id.0)
}

fn by_id(f: &Fight, id: u64) -> Option<Entity> {
    f.h.sim.world().resource::<NetIndex>().0.get(&NetId(id)).copied()
}

fn rpc_named(ps: &[Packet], pool: &StringPool, name: &str) -> usize {
    let id = pool.get(name);
    ps.iter().filter(|p| matches!(p, Packet::RpcMessage(r) if r.name_id == id)).count()
}

#[test]
fn a_pinned_bite_hurts_the_player_with_its_direction() {
    let mut f = Fight::with(content());
    let (_, bear_id) = bear(&mut f);
    let a = player(&f.h, 1);
    let before = f.h.sim.world().get::<crate::entity::player::Player>(a).unwrap().health;
    let b = BitePin { t: 0.0, attacker: bear_id, target: 0, userid: 0, damage: 20.0, damage_type: damage::BITE, pos: None, victim: 0 };
    crate::animal::bite::bite(f.h.sim.world_mut(), &b);
    let after = f.h.sim.world().get::<crate::entity::player::Player>(a).unwrap().health;
    assert!(after < before && after >= before - 20.0, "{before} → {after}");
    let out = packets(&f.wait(0.1), 1);
    let pool = f.h.sim.world().resource::<StringPool>().clone();
    assert_eq!(rpc_named(&out, &pool, "DirectionalDamage"), 1);
    assert_eq!(rpc_named(&out, &pool, "TakeDamageHit"), 1);
}

/// mortar-r3-t1: the player's last inventory run came 0.35 ms before the bite that killed them.
#[test]
fn an_inventory_run_recorded_before_a_deadly_bite_goes_first() {
    use crate::entity::inventory::PlayerInventory;
    for (ran, taken) in [(0.0002, true), (0.0009, false)] {
        let mut f = Fight::with(content());
        let (_, bear_id) = bear(&mut f);
        let a = player(&f.h, 1);
        let w = f.h.sim.world_mut();
        let before = w.get::<crate::entity::player::Player>(a).unwrap().health;
        let pins = format!(
            r#"{{"clock_ticks":{{"frame_lag":0.001}},"animals":{{"pins":[{{"uid":{bear_id},"track":[]}}],"bites":[{{"t":0.0005,"attacker":{bear_id},"target":0,"damage":9000.0,"damage_type":{}}}]}}}}"#,
            damage::BITE
        );
        w.insert_resource(super::pins::load(&pins));
        crate::animal::puppet::init(w);
        crate::animal::puppet::start_clock(w);
        let start = w.resource::<crate::sim::SimTime>().now;
        {
            let mut inv = w.get_mut::<PlayerInventory>(a).unwrap();
            let due = (start.as_secs_f64() + ran + 0.001) as f32;
            (inv.next_update, inv.next_run) = (Some(due), Some(due));
        }
        w.resource_mut::<crate::sim::SimTime>().now = start + std::time::Duration::from_micros(600);
        crate::animal::puppet::frame(w);
        crate::animal::puppet::land_late_bites(w);
        let health = w.get::<crate::entity::player::Player>(a).unwrap().health;
        assert!(health < before, "the bite landed: {before} → {health}");
        assert_eq!(w.get::<PlayerInventory>(a).unwrap().next_run.is_none(), taken, "ran at {ran}");
    }
}

/// ai12-hunt: a run known only by its send is due as before, and reads the hour of the frame that sent it.
#[test]
fn an_observed_inventory_run_keeps_the_frame_that_sent_it() {
    use crate::entity::inventory::PlayerInventory;
    let mut f = Fight::with(content());
    let a = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    let user = w.get::<crate::entity::player::Player>(a).unwrap().userid;
    let frame = 243.45f32;
    let pins = format!(r#"{{"inventory_ticks_by_user":{{"{user}":[0.104]}},"inventory_frames_by_user":{{"{user}":[{}]}}}}"#, frame.to_bits());
    w.insert_resource(super::pins::load(&pins));
    w.insert_resource(crate::populate::pinned::Delayed::default());
    crate::populate::pinned::start_clock(w);
    let start = w.resource::<crate::sim::SimTime>().seconds();
    w.get_mut::<PlayerInventory>(a).unwrap().next_update = Some(start);
    let of = |f: &Fight| f.h.sim.world().get::<PlayerInventory>(a).map(|i| (i.next_update.unwrap() - start, i.next_run, i.sent_frame)).unwrap();
    _ = f.wait(0.05);
    let (due, run, sent) = of(&f);
    assert!((due - 0.102).abs() < 1e-3, "{due}");
    assert_eq!((run, sent), (None, Some(frame)));
    _ = f.wait(0.1);
    assert_eq!(of(&f).2, None, "the next one was not seen");
}

/// Only `TigerFSM`'s `State_DeadlyAttack` sounds its impact and pushes: 15 forward, 15 to the target's side, 3 up.
#[test]
fn a_pinned_panther_bite_sounds_and_pushes_the_player() {
    for (prefab, n) in [(BEAR, 0), (PANTHER, 1)] {
        let mut f = Fight::with(content());
        let (_, attacker) = animal(&mut f, prefab);
        let b = BitePin { t: 0.0, attacker, target: 0, userid: 0, damage: 20.0, damage_type: damage::BITE, pos: None, victim: 0 };
        crate::animal::bite::bite(f.h.sim.world_mut(), &b);
        let out = packets(&f.wait(0.1), 1);
        let pool = f.h.sim.world().resource::<StringPool>().clone();
        assert_eq!(rpc_named(&out, &pool, "RPC_PlayNPCAttackImpactSound"), n);
        let push = pool.get("RPC_DoPush");
        let pushes: Vec<_> = out.iter().filter_map(|p| if let Packet::RpcMessage(r) = p { (r.name_id == push).then_some(&r.args) } else { None }).collect();
        // it faces +z, the player stands to its left
        let force: Vec<u8> = [-15.0f32, 3.0, 15.0].iter().flat_map(|x| x.to_le_bytes()).collect();
        assert_eq!(pushes, vec![&force; n]);
    }
}

#[test]
fn an_animal_killed_drops_its_corpse_which_is_gathered_then_gibbed() {
    let mut f = Fight::with(content());
    let (bear_e, bear_id) = bear(&mut f);
    let a = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    let at = w.get::<Transform>(bear_e).unwrap().position.into();
    let mut hit = HitInfo::new_damage(Some(a), bear_e, damage::BULLET, 50.0, at, at);
    crate::melee::on_attacked(w, bear_e, &mut hit);
    assert!(w.get::<Combat>(bear_e).unwrap().dead);
    let mut q = w.query_filtered::<(Entity, &Networkable), bevy_ecs::query::With<AnimalCorpse>>();
    let (corpse, corpse_net) = q.iter(w).next().map(|(e, n)| (e, n.clone())).expect("a corpse");
    assert_eq!(corpse_net.prefab_id, BEAR_CORPSE);
    assert!(w.get::<Dispenser>(corpse).is_some());
    f.wait(0.6);
    assert!(by_id(&f, bear_id).is_none(), "the bear is killed 0.5 s after its corpse drops");
    let mut gathers = 0;
    while by_id(&f, corpse_net.id.0).is_some() && gathers < 20 {
        let w = f.h.sim.world_mut();
        let mut hit = HitInfo::new_damage(Some(a), corpse, damage::SLASH, 25.0, at, at);
        hit.can_gather = true;
        crate::melee::on_attacked(w, corpse, &mut hit);
        gathers += 1;
        f.wait(0.1);
    }
    assert!(by_id(&f, corpse_net.id.0).is_none(), "the corpse stands after {gathers} gathers");
    assert!(gathers >= 2, "{gathers}");
    let w = f.h.sim.world();
    let wood = w.resource::<crate::truth::ItemDefinitions>().by_name("wood").unwrap().itemid;
    assert!(crate::building::pay::get_amount(w, a, wood) > 0, "the corpse gave its wood to {A_ID}");
}

fn with_brains(f: &mut Fight) {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/ai/prefabs-26139947.jsonl")).unwrap();
    let prefabs = rsf_ai::prefab::load(&text).into_iter().map(|(c, p)| (c, std::sync::Arc::new(p))).collect();
    f.h.sim.world_mut().insert_resource(crate::animal::brain::Ai { prefabs, nav: None, teams: rsf_ai::prefab::teams(&text), ..Default::default() });
}

fn corpses(f: &mut Fight) -> usize {
    let w = f.h.sim.world_mut();
    w.query_filtered::<Entity, bevy_ecs::query::With<AnimalCorpse>>().iter(w).count()
}

#[test]
fn a_brained_animal_drops_its_corpse_from_state_dead() {
    let mut f = Fight::with(content());
    with_brains(&mut f);
    let (e, bear_id) = bear(&mut f);
    f.wait(0.25);
    assert!(f.h.sim.world().get::<crate::animal::brain::Brain>(e).is_some(), "the bear got a brain");
    let a = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    let at = w.get::<Transform>(e).unwrap().position.into();
    let mut hit = HitInfo::new_damage(Some(a), e, damage::BULLET, 50.0, at, at);
    crate::melee::on_attacked(w, e, &mut hit);
    assert_eq!(corpses(&mut f), 0, "the corpse waits for the FSM's next tick (DeathTrans → State_Dead)");
    let mut waited = 0;
    while corpses(&mut f) == 0 && waited < 40 {
        f.wait(0.1);
        waited += 1;
    }
    assert!((1..40).contains(&waited), "the corpse dropped after {waited} frames");
    f.wait(0.6);
    assert!(by_id(&f, bear_id).is_none(), "the bear is killed 0.5 s after its corpse drops");
}

fn in_food_grid(f: &Fight, id: u64) -> bool {
    f.h.sim.world().resource::<crate::animal::brain::Ai>().hazards.food.grid.contains(&id)
}

#[test]
fn a_corpse_dropped_inside_the_brain_pass_is_food_until_killed() {
    let mut f = Fight::with(content());
    with_brains(&mut f);
    let (e, _) = bear(&mut f);
    f.wait(0.25);
    let a = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    let at = w.get::<Transform>(e).unwrap().position.into();
    let mut hit = HitInfo::new_damage(Some(a), e, damage::BULLET, 50.0, at, at);
    crate::melee::on_attacked(w, e, &mut hit);
    let mut waited = 0;
    while corpses(&mut f) == 0 && waited < 40 {
        f.wait(0.1);
        waited += 1;
    }
    let w = f.h.sim.world_mut();
    let (corpse, id) = w.query_filtered::<(Entity, &Networkable), bevy_ecs::query::With<AnimalCorpse>>().iter(w).next().map(|(c, n)| (c, n.id.0)).expect("a corpse");
    assert!(in_food_grid(&f, id), "BaseCorpse.ServerInit's Add reached the grid lent to the pass");
    crate::entity::kill::kill(f.h.sim.world_mut(), corpse);
    assert!(!in_food_grid(&f, id), "BaseCorpse.DestroyShared's Remove");
}

#[test]
fn an_entity_on_fire_is_in_the_fire_grid_until_killed_and_the_managers_tick() {
    let mut f = Fight::with(content());
    with_brains(&mut f);
    let (e, id) = bear(&mut f);
    f.wait(0.25);
    let hz = |f: &Fight| -> (bool, f64, f64) {
        let m = &f.h.sim.world().resource::<crate::animal::brain::Ai>().hazards;
        (m.fire.grid.contains(&id), m.fire.next_tick_time, m.noise.next_tick_time)
    };
    let (lit, fire_next, noise_next) = hz(&f);
    assert!(!lit);
    assert!(fire_next >= 4.0 && noise_next >= 4.0, "NpcManagers.Tick drew Range(4, 6): {fire_next} {noise_next}");
    crate::base::flags::set(f.h.sim.world_mut(), e, crate::base::flags::ON_FIRE, true);
    assert!(hz(&f).0, "OnFlagsChanged's NpcFireManager.Add");
    crate::entity::kill::kill(f.h.sim.world_mut(), e);
    assert!(!hz(&f).0, "DoServerDestroy's NpcFireManager.Remove");
}

#[test]
fn a_brain_without_a_navmesh_waits_for_it() {
    let mut f = Fight::with(content());
    with_brains(&mut f);
    let (e, _) = bear(&mut f);
    let at = f.h.sim.world().get::<Transform>(e).unwrap().position;
    let pool = f.h.sim.world().resource::<StringPool>().clone();
    let mut montages = 0;
    for _ in 0..40 {
        montages += rpc_named(&packets(&f.wait(0.25), 1), &pool, "CL_PlayMontageDelayed");
    }
    let w = f.h.sim.world();
    assert!(w.get::<crate::animal::brain::Brain>(e).is_some(), "the bear got a brain");
    let streams = format!("{:?}", w.resource::<crate::rand::SimStreams>());
    let ai_sites = ["State_", "Eqs.", "RustNavMeshAgent.", "SenseComponent.", "ArrayEx."];
    assert!(!ai_sites.iter().any(|s| streams.contains(s)), "WaitForNavmesh draws nothing: {streams}");
    assert_eq!((montages, w.get::<Transform>(e).unwrap().position), (0, at));
}
