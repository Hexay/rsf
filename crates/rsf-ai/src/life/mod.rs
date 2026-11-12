//! The FSM oracle (docs/server/AI.md § Oracle): replays each animal's life from vanilla's probe
//! records — its `InitShared`, every `FSMComponent.Tick`, hurts and death — through the port, with
//! unported state bodies and world-reading guards answered from the records (tallied), and checks
//! every guard result, state change, status, `nextRefreshTime`, `_lastTickTime` and the Random
//! state after each call.

mod agent_env;
mod dead_env;
pub mod env;
pub mod facts;
pub mod loco;
mod montage_env;
pub mod record;
pub mod script;
pub mod state;
pub mod targeting;
pub mod vision;

use std::collections::BTreeMap;

use serde_json::Value;

use crate::animal::basic::{self, BasicParams};
use crate::fsm::Fsm;
use loco::{Loco, World};
use record::{Rec, f64_hex};
use script::Script;

#[derive(Debug, Default)]
pub struct Life {
    pub ent: u64,
    pub ticks: usize,
    pub states: usize,
    /// What the port took from the records instead of computing, by kind.
    pub tally: BTreeMap<String, usize>,
    /// What ours computed that the records confirmed, by kind.
    pub checked: BTreeMap<String, usize>,
    /// None = the whole recorded life matched.
    pub err: Option<String>,
}

/// Groups a probe.jsonl's records per entity, in call order.
pub fn by_entity(text: &str) -> BTreeMap<u64, Vec<Rec>> {
    let mut all: Vec<Rec> = text.lines().filter_map(Rec::parse).collect();
    all.sort_by_key(|r| r.seq);
    record::inherit_owners(&mut all);
    let mut m: BTreeMap<u64, Vec<Rec>> = BTreeMap::new();
    for r in all {
        if let Some(e) = r.ent {
            m.entry(e).or_default().push(r);
        }
    }
    m
}

const TICK: &str = "Rust.Ai.Gen2.FSMComponent.Tick";

/// The stream is a BasicAnimalFsm's whole life: its first state change is `InitShared`'s.
pub fn is_basic_birth(s: &[Rec]) -> bool {
    let basic = s.iter().find(|r| r.f == TICK).is_some_and(|r| r.this_type.as_deref() == Some("BasicAnimalFsm"));
    let first = s.iter().find(|r| r.f == "Rust.Ai.Gen2.FSMComponent.SetState");
    basic
        && first.is_some_and(|r| {
            r.name("newState.Name") == Some("WaitForNavmesh") && r.v.get("this.CurrentState.Name").is_none_or(Value::is_null)
        })
}

/// The FSM's prefab fields, as its first tick recorded them.
pub fn basic_params(s: &[Rec]) -> BasicParams {
    let mut p = BasicParams::default();
    let Some(t) = s.iter().find(|r| r.f == TICK) else { return p };
    let f = |k: &str, d: f32| t.pre.get(k).and_then(record::f32_hex).unwrap_or(d);
    p.attack_range = f("attackRange", p.attack_range);
    p.attack_interval = f("attackIntervalSeconds", p.attack_interval);
    p.chase_give_up = f("chaseGiveUpSeconds", p.chase_give_up);
    p.cooldown = f("cooldownSeconds", p.cooldown);
    p.flee_below = f("fleeBelowHealthFraction", p.flee_below);
    p.sleep_chance = f("sleepChance", p.sleep_chance);
    p
}

/// A BasicAnimalFsm life, from its `InitShared` (`None`: not one, or born before the capture).
/// With `world`, the agent and its navmesh are ours ([`loco`]); without, answered.
pub fn replay_basic(ent: u64, recs: Vec<Rec>, world: Option<&World>) -> Option<Life> {
    let s = record::stream(recs);
    if !is_basic_birth(&s) {
        return None;
    }
    let p = &basic_params(&s);
    let start = s.iter().position(|r| r.f == "Rust.Ai.Gen2.FSMComponent.SetState")?;
    let first = &s[start];
    let mut life = Life { ent, ..Default::default() };
    let mut h = Script::new(&s);
    h.pos = start;
    h.env.now = f64::from(first.time.unwrap_or(0.0));
    h.env.frame = first.frame.unwrap_or(0);
    h.env.rng = first.pre_rng.unwrap_or_default();
    if let Some(w) = world {
        match start_loco(w, &s, start, h.env.dt) {
            Ok(l) => h.env.loco = l,
            Err(e) => h.fail(e),
        }
    }
    let (mut f, handles) = basic::build::<Script>(p);
    basic::start(&mut f, &mut h);
    while h.env.err.is_none() && h.pos < s.len() {
        let r = &s[h.pos];
        let end = record::subtree_end(&s, h.pos);
        if let Some(fr) = r.frame {
            h.env.advance(fr, r.time.unwrap_or(0.0));
        }
        if let Some(l) = &mut h.env.loco {
            l.edits_before(r.seq);
            if let Some(e) = l.agent.unported {
                h.fail(format!("agent: unported {e}"));
            }
        }
        let at = |h: &mut Script| {
            h.env.now = f64::from(r.time.unwrap_or(0.0));
            h.env.frame = r.frame.unwrap_or(h.env.frame);
        };
        match r.f.as_str() {
            TICK => {
                h.pos += 1;
                at(&mut h);
                h.env.rng = r.pre_rng.unwrap_or(h.env.rng);
                h.env.senses = facts::at_tick(r, false);
                h.tick = Some(r);
                check_pose(&mut h, r);
                let before = f.history.len();
                f.tick(&mut h);
                life.ticks += 1;
                life.states += f.history.len().saturating_sub(before);
                check_tick(&mut h, &f, r, end);
            }
            "Rust.Ai.Gen2.BasicAnimalFsm.Hurt" => {
                h.pos += 1;
                at(&mut h);
                let can = s[h.pos..end].iter().find(|x| x.method() == "CanTarget");
                let attacker = can.and_then(facts::facts);
                if let Some(a) = &attacker {
                    h.env.senses.note_attacker(a, ent, h.env.now);
                }
                let ours = h.env.senses.can_target(attacker.as_ref(), h.env.now);
                h.env.checked("senses:Hurt.CanTarget");
                if can.and_then(|x| x.ret()?.as_bool()) != Some(ours) {
                    h.fail(format!("Hurt #{}: CanTarget(attacker) ours {ours}", r.seq));
                }
                if ours {
                    f.trigger(h.env.now, handles.attacked, None);
                    if f.current != Some(handles.dead) {
                        f.force_tick();
                    }
                }
                h.pos = end;
            }
            "Rust.Ai.Gen2.BasicAnimalFsm.OnDied" => {
                // the death clip's root motion moves it from here (not ported)
                if let Some(l) = h.env.loco.take() {
                    let a = &l.agent;
                    h.env.corpse = Some(state::Corpse { speed: a.desired, speeds: a.p.speeds, rotation: a.rotation });
                }
                f.trigger(h.env.now, handles.death, Some(()));
                h.pos = end;
            }
            _ if targeting::is_checked(r) => {
                targeting::check(&mut h.env, &s, h.pos, end);
                h.pos = end;
            }
            "Rust.Ai.Gen2.State_AnimalBite.DoDamage" => {
                let due = h.env.bite_due.take();
                check_invoke(&mut h, r, due, "bite DoDamage");
                h.pos = end;
            }
            "Rust.Ai.Gen2.State_Dead.StartRagdoll" => {
                let due = h.env.ragdoll_due.take();
                check_invoke(&mut h, r, due, "StartRagdoll");
                h.pos = end;
            }
            _ => h.pos = end,
        }
    }
    life.err = h.env.err.take();
    if let (Some(e), Some(d)) = (&mut life.err, h.env.loco.as_ref().and_then(|l| l.diverged.as_ref())) {
        e.push_str(&format!(" [agent first differed at {d}]"));
    }
    life.tally = std::mem::take(&mut h.env.tally);
    life.checked = std::mem::take(&mut h.env.checked);
    Some(life)
}

const AGENT_TICK: &str = "Rust.Ai.Gen2.RustNavMeshAgent.Tick";

/// The life's agent from its first agent-tick record (its prefab fields), born at the pose of the
/// first state call; Ok(None) for captures without agent records.
fn start_loco<'w>(w: &'w World, s: &[Rec], start: usize, dt: f32) -> Result<Option<Loco<'w>>, String> {
    let Some(p) = s.iter().find(|r| r.f == AGENT_TICK).and_then(loco::params) else { return Ok(None) };
    let birth = s[start..].iter().find(|r| r.pre.contains_key("Owner.transform.position")).ok_or("no birth pose")?;
    Loco::new(w, p, birth, dt).map(Some)
}

/// The owner's pose at an FSM tick: ours' agent moved it there.
fn check_pose(h: &mut Script, r: &Rec) {
    let Some(l) = &h.env.loco else { return };
    let (pos, rot) = (l.agent.position, l.agent.rotation);
    let theirs = r.pre_v3("baseEntity.transform.position");
    let q: Option<Vec<u32>> = r.pre.get("baseEntity.transform.rotation").and_then(Value::as_array).map(|a| a.iter().filter_map(record::f32_hex).map(f32::to_bits).collect());
    h.env.checked("agent: position at tick");
    if theirs.map(|p| p.map(f32::to_bits)) != Some(pos.map(f32::to_bits)) {
        return h.fail(format!("tick #{} frame {:?}: position {pos:?}, vanilla {theirs:?}", r.seq, r.frame));
    }
    let Some(q) = q.filter(|q| q.len() == 4) else { return h.fail(format!("tick #{}: no rotation", r.seq)) };
    if q == rot.map(f32::to_bits) {
        return h.env.checked("agent: rotation at tick");
    }
    // Burst's acos/sin (Standard precision) are its own, not libm: docs/server/AI.md § Locomotion
    let ord = |b: u32| if b & 0x8000_0000 != 0 { -i64::from(b & 0x7fff_ffff) } else { i64::from(b) };
    let ulps = q.iter().zip(rot).map(|(&a, b)| (ord(a) - ord(b.to_bits())).unsigned_abs()).max().unwrap_or(0);
    if ulps > ROTATION_ULPS {
        return h.fail(format!("tick #{} frame {:?}: rotation {rot:?}, vanilla {q:x?} ({ulps} ulps)", r.seq, r.frame));
    }
    h.env.checked("agent: rotation at tick, ≤ 16 ulps (Burst trig)");
}

/// How far ours' interpolated rotation may sit from vanilla's.
const ROTATION_ULPS: u64 = 16;

/// An `Owner.Invoke` runs on the first frame at or past the due time ours set.
fn check_invoke(h: &mut Script, r: &Rec, due: Option<f64>, what: &str) {
    let Some(t) = r.time else { return };
    let Some(due) = due else { return h.fail(format!("{what} at {t}: ours never invoked it")) };
    let t = f64::from(t);
    h.env.checked(&format!("{what} time"));
    if !(t >= due && t - f64::from(h.env.dt) < due) {
        h.fail(format!("{what} at {t}, ours due {due}"));
    }
}

fn check_tick(h: &mut Script, f: &Fsm<Script>, r: &Rec, end: usize) {
    if h.env.err.is_some() {
        return;
    }
    if h.pos < end {
        return h.fail("vanilla made calls in the tick ours did not".into());
    }
    let ours = f.current_name();
    let theirs = r.post.get("CurrentState.Name").and_then(Value::as_str);
    if ours != theirs {
        return h.fail(format!("tick #{}: state {ours:?}, vanilla {theirs:?}", r.seq));
    }
    let nrt = r.post.get("nextRefreshTime").and_then(f64_hex);
    if nrt != Some(f.next_refresh) {
        return h.fail(format!("tick #{}: nextRefreshTime {}, vanilla {nrt:?}", r.seq, f.next_refresh));
    }
    let ltt = r.post.get("_lastTickTime").and_then(f64_hex);
    if ltt != f.last_tick {
        return h.fail(format!("tick #{}: _lastTickTime {:?}, vanilla {ltt:?}", r.seq, f.last_tick));
    }
    if r.post_rng.is_some_and(|s| s != h.env.rng) {
        h.fail(format!("tick #{}: Random state differs", r.seq));
    }
}
