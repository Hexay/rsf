//! The ported state bodies of one animal, their prefab fields read from vanilla's first record
//! of each state (the truth dump has no FSM data).

use serde_json::Value;

use super::env::{EnvState, RecEnv};
use super::record::{Rec, f32_hex};
use crate::animal::Kind;
use crate::animal::env::WaterAvoidance;
use crate::animal::states::{Bite, MontageLoop, Roam};
use crate::fsm::Status;
use crate::montage::Clip;

#[derive(Debug, Default)]
pub struct Bodies {
    /// By state name (Idle, Sleep).
    pub loops: Vec<(String, MontageLoop)>,
    pub roam: Option<Roam>,
    pub bite: Option<Bite>,
}

fn f(r: &Rec, k: &str, d: f32) -> f32 {
    r.pre_f32(k).unwrap_or(d)
}

fn clips(v: Option<&Value>) -> Vec<Clip> {
    match v {
        Some(Value::Array(a)) => a.iter().filter_map(f32_hex).map(|length| Clip { name: String::new(), length }).collect(),
        Some(v) => f32_hex(v).map(|length| Clip { name: String::new(), length }).into_iter().collect(),
        None => Vec::new(),
    }
}

fn montage_loop(r: &Rec, random: bool) -> MontageLoop {
    MontageLoop {
        min: f(r, "MinDuration", 7.0),
        max: f(r, "MaxDuration", 14.0),
        speed: f(r, "PlaybackSpeed", 1.0),
        fallback: f(r, "FallbackDuration", 1.0),
        clips: clips(r.pre.get(if random { "Animations.*.length" } else { "Animation.length" })),
        random,
        ..Default::default()
    }
}

fn roam(r: &Rec) -> Roam {
    let i = |k: &str, d: i64| r.pre.get(k).and_then(Value::as_i64).unwrap_or(d);
    let d = r.pre.get("distanceRange").and_then(Value::as_array);
    let d = |n: usize, x: f32| d.and_then(|a| f32_hex(a.get(n)?)).unwrap_or(x);
    Roam {
        distance: [d(0, 10.0), d(1, 20.0)],
        home_radius: f(r, "homeRadius", 50.0),
        min_speed: i("minSpeed", 0) as i32,
        max_speed: i("maxSpeed", 4) as i32,
        use_min_for_min_speed: r.pre.get("useDistanceRangeMinforMinSpeed").and_then(Value::as_bool).unwrap_or(false),
        water: WaterAvoidance::from_i64(i("waterAvoidance", 0)),
        spawn: r.pre_v3("spawnPosition"),
    }
}

fn bite(r: &Rec) -> Bite {
    Bite {
        clip: clips(r.pre.get("Animation.length")).into_iter().next(),
        speed: f(r, "PlaybackSpeed", 1.0),
        fallback: f(r, "FallbackDuration", 1.0),
        damage_at: f(r, "DamageAtClipFraction", 0.35),
        interp: 0.1,
        ..Default::default()
    }
}

impl Bodies {
    fn montage(&mut self, r: &Rec, name: &str, random: bool) -> &mut MontageLoop {
        let i = match self.loops.iter().position(|l| l.0 == name) {
            Some(i) => i,
            None => {
                self.loops.push((name.into(), montage_loop(r, random)));
                self.loops.len() - 1
            }
        };
        &mut self.loops[i].1
    }

    /// Runs ours for `method` of state `name`; None = that body is not ported.
    pub fn run(&mut self, env: &mut RecEnv, r: &Rec, kind: Kind, name: &str, method: &str, dt: f32) -> Option<Status> {
        let s = match (kind, method) {
            (Kind::Nothing, _) => Status::NONE,
            (Kind::Idle | Kind::Sleep, m) => {
                let l = self.montage(r, name, kind == Kind::Idle);
                match m {
                    ".OnStateEnter" => l.enter(env),
                    ".OnStateUpdate" => l.update(env, dt),
                    _ => {
                        l.exit(env);
                        Status::NONE
                    }
                }
            }
            (Kind::Roam, m) => {
                let ro = self.roam.get_or_insert_with(|| roam(r));
                match m {
                    ".OnStateEnter" => ro.enter(env),
                    ".OnStateUpdate" => ro.update(env),
                    _ => {
                        ro.exit(env);
                        Status::NONE
                    }
                }
            }
            (Kind::Attack, m) => {
                let b = self.bite.get_or_insert_with(|| bite(r));
                match m {
                    ".OnStateEnter" => b.enter(env),
                    ".OnStateUpdate" => b.update(env, dt),
                    _ => {
                        b.exit(env);
                        Status::NONE
                    }
                }
            }
            _ => return None,
        };
        Some(s)
    }

    /// Ours' state fields against vanilla's at the call's exit.
    pub fn check_post(&self, env: &mut EnvState, r: &Rec, kind: Kind) -> Option<String> {
        let name = r.name("this.Name")?;
        if matches!(kind, Kind::Idle | Kind::Sleep) {
            let l = &self.loops.iter().find(|l| l.0 == name)?.1;
            let theirs = r.post_f32("remaining")?;
            env.checked("montage remaining");
            if theirs.to_bits() != l.remaining.to_bits() {
                return Some(format!("remaining {}, vanilla {theirs}", l.remaining));
            }
        }
        None
    }
}
