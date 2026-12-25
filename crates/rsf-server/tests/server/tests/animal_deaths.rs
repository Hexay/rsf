//! `State_Dead`: a dead animal plays its death clip, then drops its corpse and is killed 0.5 s
//! later (a type without a corpse is killed at once). Without a brain, as a puppet, through the
//! live herd's own FSM, and across a restart. The clip lengths of the first and last are truth's.

use bevy_ecs::prelude::{Entity, World};
use rsf_ai::animal::dead::Dead;
use rsf_ai::livestock::flags;
use rsf_ai::montage::Clip;
use rsf_net::Packet;
use serde_json::{Value, json};

use super::damage_fixture::{Fight, truth_files};
use super::harness::{Harness, packets};
use super::livestock_live::{BARE, COW, FRAME, spawn, world, world_with};
use super::pins::load;
use crate::animal::brain::env::anim_hash;
use crate::combat::hit::HitInfo;
use crate::combat::{damage, hurt};
use crate::entity::saved::Restored;
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::math::Vec3;
use crate::sim::Content;
use crate::truth::StringPool;

const PANTHER: u32 = 0x7300_0010;
const RABBIT: &str = "assets/rust.ai/agents/rabbit/rabbit.prefab";
const CROCODILE: &str = "assets/rust.ai/agents/crocodile/crocodile.prefab";
const SHEEP: &str = "assets/rust.ai/agents/sheep/sheep.prefab";

/// A killing shot along `z` (every animal here faces +z: 1 comes from behind it).
fn shoot(w: &mut World, e: Entity, z: f32) {
    let at: rsf_physics::Vec3 = w.get::<Transform>(e).unwrap().position.into();
    let mut hit = HitInfo::new_damage(None, e, damage::BULLET, 10_000.0, at, at - rsf_physics::v3(0.0, 0.0, 2.0 * z));
    hit.point_end = at;
    crate::melee::on_attacked(w, e, &mut hit);
    assert!(dead(w, e), "the shot kills it");
}

fn dead(w: &World, e: Entity) -> bool {
    w.get::<hurt::Combat>(e).is_some_and(|c| c.dead)
}

fn id(w: &World, e: Entity) -> u64 {
    w.get::<Networkable>(e).unwrap().id.0
}

fn has_corpse(w: &mut World, animal: u64) -> bool {
    w.query::<&Restored>().iter(w).any(|r| r.0.corpse.as_ref().is_some_and(|c| c.parent_id.0 == animal))
}

/// Seconds until each animal's corpse is there and until it is gone itself.
fn watch(h: &mut Harness, ids: &[u64], seconds: f32) -> Vec<(Option<f32>, Option<f32>)> {
    let start = crate::clocks::vanilla::time(h.sim.world());
    let mut seen = vec![(None, None); ids.len()];
    for _ in 0..(seconds / FRAME.as_secs_f32()) as u32 {
        h.advance(FRAME);
        let w = h.sim.world_mut();
        let t = (crate::clocks::vanilla::time(w) - start) as f32;
        for (&id, s) in ids.iter().zip(&mut seen) {
            if s.0.is_none() && has_corpse(w, id) {
                s.0 = Some(t);
            }
            if s.1.is_none() && !w.resource::<NetIndex>().0.contains_key(&NetId(id)) {
                s.1 = Some(t);
            }
        }
    }
    seen
}

/// `t` is `want`, or up to `late` after it, plus the frames that see it.
fn near(t: Option<f32>, want: f32, late: f32) -> bool {
    t.is_some_and(|t| t >= want - 0.001 && t <= want + late + 0.1)
}

#[test]
fn animals_without_a_brain_play_their_death_clip_first() {
    let Some(mut h) = world_with(|c| (c.ai.prefabs, c.ai.navmesh) = (None, None)) else { return };
    let w = h.sim.world_mut();
    let mut at = |path, i: f32| spawn(w, path, (BARE.0 + 8.0 * i, BARE.1));
    let all = [at(RABBIT, 0.0), at(CROCODILE, 1.0), at(SHEEP, 2.0), at(SHEEP, 3.0), at(SHEEP, 4.0), at(SHEEP, 5.0)];
    h.advance(FRAME);
    let w = h.sim.world_mut();
    let [rabbit, crocodile, front, behind, lying, old] = all;
    crate::livestock::herd::set_networked_flag(w, lying, flags::RESTING as i32, true);
    shoot(w, rabbit, -1.0);
    shoot(w, crocodile, -1.0);
    shoot(w, front, -1.0);
    shoot(w, behind, 1.0);
    shoot(w, lying, -1.0);
    assert!(hurt::die(w, old));
    crate::animal::on_died(w, old, None);
    let slept = [lying, old].map(|e| crate::base::flags::has(w, e, flags::SLEEPING as i32));
    assert_eq!(slept, [false, true], "a lying one keeps its pose, a standing one lies down");
    let ids = all.map(|e| id(w, e));
    // clip - threshold + 0.1; a corpse, then the animal's kill 0.5 s later
    let corpse = [None, Some(1.733_333 - 0.4), Some(2.333_333 - 0.4), Some(2.133_333 - 0.4), Some(0.1), Some(6.1)];
    let gone = corpse.map(|c| c.map_or(0.8 + 15.1, |c| c + 0.5));
    let seen = watch(&mut h, &ids, 17.0);
    for (i, s) in seen.iter().enumerate() {
        assert!(corpse[i].map_or(s.0.is_none(), |c| near(s.0, c, 0.0)), "corpse {i}: {seen:?}");
        assert!(near(s.1, gone[i], 0.05), "gone {i}: {seen:?}");
    }
}

#[test]
fn a_live_cow_dies_through_its_fsm() {
    let Some(mut h) = world() else { return };
    let w = h.sim.world_mut();
    let shot = spawn(w, COW, BARE);
    let old = spawn(w, COW, (BARE.0 + 8.0, BARE.1));
    for _ in 0..30 {
        h.advance(FRAME);
    }
    let w = h.sim.world_mut();
    let ids = [shot, old].map(|e| id(w, e));
    let r = w.get::<Transform>(shot).unwrap().rotation;
    let q = crate::math::unity::euler(rsf_physics::v3(r.x, r.y, r.z));
    let f = rsf_ai::math::rotate([q.x, q.y, q.z, q.w], [0.0, 0.0, 1.0]);
    let at: rsf_physics::Vec3 = w.get::<Transform>(shot).unwrap().position.into();
    let mut hit = HitInfo::new_damage(None, shot, damage::BULLET, 10_000.0, at, at + rsf_physics::v3(f[0], f[1], f[2]));
    hit.point_end = at;
    crate::melee::on_attacked(w, shot, &mut hit);
    assert!(hurt::die(w, old));
    crate::animal::on_died(w, old, None);
    assert!(!crate::base::flags::has(w, old, flags::SLEEPING as i32), "State_Dead is entered on the FSM's next tick");
    let seen = watch(&mut h, &ids, 8.0);
    // the FSM's refresh: at most 0.5 s until it enters State_Dead
    for (s, corpse) in seen.iter().zip([2.166_667 - 0.4, 6.1]) {
        assert!(near(s.0, corpse, 0.5), "corpse: {seen:?}");
        assert!(near(s.1, s.0.unwrap() + 0.5, 0.05), "gone: {seen:?}");
    }
}

/// The damage fixture with a panther whose clips are 1 s (static) and 2 s (forward), no corpse.
fn content() -> Content {
    let mut files = truth_files();
    let mut pool: Value = serde_json::from_str(&files[0]).unwrap();
    pool["byName"]["cl_playmontagedelayed"] = json!(0x7300_0013);
    files[0] = pool.to_string();
    let mut e: Vec<Value> = serde_json::from_str(&files[1]).unwrap();
    e.push(json!({"prefabID": PANTHER, "path": "assets/test/panther.prefab", "type": "Panther",
        "typeChain": ["Panther", "BaseNPC2", "BaseCombatEntity", "BaseEntity"], "fields": {"startHealth": 30.0}}));
    files[1] = Value::Array(e).to_string();
    let mut truth = crate::truth::parse(&files).unwrap();
    let clip = |name: &str, length| Some(Clip { name: name.into(), length });
    let dead = Dead { static_clip: clip("still", 1.0), forward_clip: clip("ahead", 2.0), ragdoll_below: 0.5, interp: 0.1, ..Default::default() };
    truth.prefabs.corpses.insert(PANTHER, None);
    truth.prefabs.deaths.insert(PANTHER, dead);
    Content { truth, ..Default::default() }
}

fn panther(f: &mut Fight) -> (Entity, u64) {
    let at = Vec3::new(f.a_pos.x + 2.0, f.a_pos.y, f.a_pos.z);
    let w = f.h.sim.world_mut();
    let e = crate::entity::spawn::spawn_prefab(w, PANTHER, at, Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
    crate::lifecycle::server_init(w, e);
    (e, id(w, e))
}

/// The montage RPCs sent and the seconds until `id` is gone.
fn until_gone(f: &mut Fight, id: u64, seconds: f32) -> (Vec<i32>, Option<f32>) {
    let start = crate::clocks::vanilla::time(f.h.sim.world());
    let rpc = f.h.sim.world().resource::<StringPool>().get("CL_PlayMontageDelayed");
    let mut played = Vec::new();
    for _ in 0..(seconds / 0.05) as u32 {
        for p in packets(&f.wait(0.05), 1) {
            if let Packet::RpcMessage(r) = p && r.name_id == rpc {
                played.push(i32::from_le_bytes(r.args[..4].try_into().unwrap()));
            }
        }
        if !f.h.sim.world().resource::<NetIndex>().0.contains_key(&NetId(id)) {
            return (played, Some((crate::clocks::vanilla::time(f.h.sim.world()) - start) as f32));
        }
    }
    (played, None)
}

#[test]
fn a_brainless_animal_sends_its_clip_and_waits_for_it() {
    for (z, name, wait) in [(-1.0, "still", 0.6), (1.0, "ahead", 1.6)] {
        let mut f = Fight::with(content());
        let (e, id) = panther(&mut f);
        f.wait(0.1);
        shoot(f.h.sim.world_mut(), e, z);
        let (played, gone) = until_gone(&mut f, id, 3.0);
        assert_eq!(played, [anim_hash(name)]);
        assert!(near(gone, wait, 0.0), "{name}: {gone:?}");
    }
}

/// Shot from the front ours would play "still": the pinned clip and its time win, sent once.
#[test]
fn a_puppet_waits_from_its_pinned_death_montage() {
    for (pinned_at, shot_at, wait) in [(0.5, 0.2, 0.3 + 1.6), (0.2, 0.5, 1.6 - 0.3)] {
        let mut f = Fight::with(content());
        let (e, id) = panther(&mut f);
        let p = w_pos(&f, e);
        let args: String = anim_hash("ahead").to_le_bytes().iter().map(|b| format!("{b:02x}")).collect();
        let pins = json!({"animals": {"pins": [{"uid": id, "start": {"t": 0.0, "pos": p, "rot": [0.0, 0.0, 0.0]},
            "rpcs": [{"t": pinned_at, "name": 0x7300_0013, "args": args}]}]}});
        let w = f.h.sim.world_mut();
        w.insert_resource(load(&pins.to_string()));
        crate::animal::puppet::init(w);
        crate::animal::puppet::start_clock(w);
        let mut early = 0;
        for _ in 0..(shot_at / 0.05_f32).round() as u32 {
            early += packets(&f.wait(0.05), 1).iter().filter(|p| matches!(p, Packet::RpcMessage(r) if r.name_id == 0x7300_0013)).count();
        }
        shoot(f.h.sim.world_mut(), e, -1.0);
        let (played, gone) = until_gone(&mut f, id, 4.0);
        assert_eq!(early + played.len(), 1, "the pin sends it, ours does not");
        assert!(gone.is_some_and(|g| (g - wait).abs() < 0.11), "pinned at {pinned_at}: {gone:?}, not {wait}");
    }
}

fn w_pos(f: &Fight, e: Entity) -> [f32; 3] {
    let p = f.h.sim.world().get::<Transform>(e).unwrap().position;
    [p.x, p.y, p.z]
}

/// `Invoke` isn't saved, `lifestate` is (`BaseCombatEntity.Load`), and the FSM starts afresh.
#[test]
fn an_animal_saved_while_dying_stays_dead_after_a_restart() {
    let mut f = Fight::with(content());
    let (e, id) = panther(&mut f);
    f.wait(0.1);
    shoot(f.h.sim.world_mut(), e, -1.0);
    f.wait(0.2);
    let mut h = super::persist::restart(f.h.sim.world(), content());
    for _ in 0..60 {
        h.advance(FRAME);
    }
    let w = h.sim.world();
    let e = w.resource::<NetIndex>().0.get(&NetId(id)).copied().expect("the save holds it, nothing kills it");
    assert!(dead(w, e) && !hurt::die(h.sim.world_mut(), e), "dead, so it can't die again");
}
