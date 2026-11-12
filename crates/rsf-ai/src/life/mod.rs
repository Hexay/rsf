//! The FSM oracle (docs/server/AI.md § Oracle): replays each animal's life from vanilla's probe
//! records — its `InitShared`, every `FSMComponent.Tick`, hurts and death — through the port, with
//! states' statuses and world-reading guards answered from the records, and checks every guard
//! result, state change, `nextRefreshTime`, `_lastTickTime` and the Random state after each tick.

pub mod record;
pub mod script;

use std::collections::BTreeMap;

use serde_json::Value;

use crate::animal::basic::{self, BasicParams};
use crate::fsm::Fsm;
use record::{Rec, f64_hex};
use script::Script;

#[derive(Debug, Default)]
pub struct Life {
    pub ent: u64,
    pub ticks: usize,
    pub states: usize,
    /// None = the whole recorded life matched.
    pub err: Option<String>,
}

/// Groups a probe.jsonl's records per entity, in call order.
pub fn by_entity(text: &str) -> BTreeMap<u64, Vec<Rec>> {
    let mut all: Vec<Rec> = text.lines().filter_map(Rec::parse).collect();
    all.sort_by_key(|r| r.seq);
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
pub fn replay_basic(ent: u64, recs: Vec<Rec>) -> Option<Life> {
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
    h.now = f64::from(first.time.unwrap_or(0.0));
    h.rng = first.pre_rng.unwrap_or_default();
    let (mut f, handles) = basic::build::<Script>(p);
    basic::start(&mut f, &mut h);
    while h.err.is_none() && h.pos < s.len() {
        let r = &s[h.pos];
        let end = h.pos + 1 + s[h.pos + 1..].iter().take_while(|x| x.depth > r.depth).count();
        match r.method() {
            "Tick" if r.f == TICK => {
                h.pos += 1;
                h.now = f64::from(r.time.unwrap_or(0.0));
                h.rng = r.pre_rng.unwrap_or(h.rng);
                let before = f.history.len();
                f.tick(&mut h);
                life.ticks += 1;
                life.states += f.history.len().saturating_sub(before);
                check_tick(&mut h, &f, r, end);
            }
            "Hurt" => {
                h.pos += 1;
                h.now = f64::from(r.time.unwrap_or(0.0));
                let can = s[h.pos..end].iter().find(|x| x.method() == "CanTarget").and_then(|x| x.ret()?.as_bool());
                if can == Some(true) {
                    f.trigger(h.now, handles.attacked, None);
                    if f.current != Some(handles.dead) {
                        f.force_tick();
                    }
                }
                h.pos = end;
            }
            "OnDied" => {
                f.trigger(h.now, handles.death, Some(()));
                h.pos = end;
            }
            _ => h.pos = end,
        }
    }
    life.err = h.err;
    Some(life)
}

fn check_tick(h: &mut Script, f: &Fsm<Script>, r: &Rec, end: usize) {
    if h.err.is_some() {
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
    if r.post_rng.is_some_and(|s| s != h.rng) {
        h.fail(format!("tick #{}: Random state differs", r.seq));
    }
}
