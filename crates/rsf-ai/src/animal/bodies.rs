//! One animal's state bodies, each built from its prefab fields as vanilla's probe recorded them
//! at the state's first call (the truth dump has no FSM data): the oracle passes that record, the
//! server its prefab's ([`super::prefab`]).

use serde_json::Value;

use super::Kind;
use super::chase::{Flee, MoveToTarget};
use super::critter_states::RandomIdle;
use super::dead::Dead;
use super::env::{AnimalEnv, WaterAvoidance};
use super::states::{Bite, MontageLoop, Roam};
use crate::fsm::Status;
use crate::life::record::{Rec, f32_hex};
use crate::math::V3;
use crate::montage::Clip;

#[derive(Debug, Default)]
pub struct Bodies {
    /// By state name (Idle, Sleep).
    pub loops: Vec<(String, MontageLoop)>,
    pub roam: Option<Roam>,
    pub bite: Option<Bite>,
    pub chase: Option<MoveToTarget>,
    pub flee: Option<Flee>,
    pub startle: Option<Flee>,
    pub random_idle: Option<RandomIdle>,
    pub dead: Option<Dead>,
}

fn random_idle(r: &Rec) -> RandomIdle {
    RandomIdle { clips: clips(r, "animations.*"), anim: None }
}

pub(crate) fn dead(r: &Rec) -> Dead {
    Dead {
        static_clip: clips(r, "staticDeathAnim.inPlaceAnimation").pop(),
        forward_clip: clips(r, "forwardMotionDeathAnim.inPlaceAnimation").pop(),
        swimming_clip: clips(r, "swimmingDeathAnim.inPlaceAnimation").pop(),
        ragdoll_below: f(r, "ragdollWhenAnimRemainingTimeIsBelow", 0.5),
        interp: super::dead::INTERP,
        ..Dead::default()
    }
}

pub(crate) fn f(r: &Rec, k: &str, d: f32) -> f32 {
    r.pre_f32(k).unwrap_or(d)
}

/// The clips of field `k` (`Animations.*` or `Animation`): lengths, and names when recorded.
pub(crate) fn clips(r: &Rec, k: &str) -> Vec<Clip> {
    let list = |v: Option<&Value>| match v {
        Some(Value::Array(a)) => a.clone(),
        Some(v) => vec![v.clone()],
        None => Vec::new(),
    };
    let names = list(r.pre.get(&format!("{k}.name")));
    let lengths = list(r.pre.get(&format!("{k}.length")));
    lengths
        .iter()
        .enumerate()
        .filter_map(|(i, l)| {
            let name = names.get(i).and_then(Value::as_str).unwrap_or_default().to_owned();
            Some(Clip { name, length: f32_hex(l)? })
        })
        .collect()
}

fn montage_loop(r: &Rec, random: bool) -> MontageLoop {
    MontageLoop {
        min: f(r, "MinDuration", 7.0),
        max: f(r, "MaxDuration", 14.0),
        speed: f(r, "PlaybackSpeed", 1.0),
        fallback: f(r, "FallbackDuration", 1.0),
        clips: clips(r, if random { "Animations.*" } else { "Animation" }),
        random,
        ..Default::default()
    }
}

pub(crate) fn roam(r: &Rec) -> Roam {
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

pub(crate) fn flag(r: &Rec, k: &str, d: bool) -> bool {
    r.pre.get(k).and_then(Value::as_bool).unwrap_or(d)
}

pub(crate) fn int(r: &Rec, k: &str, d: i64) -> i64 {
    r.pre.get(k).and_then(Value::as_i64).unwrap_or(d)
}

pub(crate) fn move_to(r: &Rec) -> MoveToTarget {
    MoveToTarget {
        gait: int(r, "speed", 5) as i32,
        succeed_at_destination: flag(r, "succeedWhenDestinationIsReached", true),
        stop_at_destination: flag(r, "stopAtDestination", true),
        acceleration: f(r, "accelerationOverride", 0.0),
        deceleration: f(r, "decelerationOverride", 0.0),
        stopping_distance: f(r, "stoppingDistanceOverride", 0.0),
        off_navmesh_radius: r.pre_f32("offNavmeshSampleRadius"),
    }
}

pub(crate) fn flee(r: &Rec) -> Flee {
    Flee {
        desired_distance: f(r, "desiredDistance", 50.0),
        distance: f(r, "distance", 20.0),
        gait: int(r, "speed", 4) as i32,
        max_attempts: int(r, "maxAttempts", 3) as i32,
        water: WaterAvoidance::from_i64(int(r, "waterAvoidance", 0)),
        clear_target_on_exit: flag(r, "clearSensesTargetOnExit", false),
        ..Default::default()
    }
}

fn bite(r: &Rec) -> Bite {
    Bite {
        chase: move_to(r),
        clip: clips(r, "Animation").into_iter().next(),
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

    /// Montage loop `name`'s `OnStateUpdate` time spent before ours restored it (one `remaining -= dt`
    /// per vanilla tick); false when `name` is no montage loop.
    pub fn elapse(&mut self, name: &str, dts: &[f32]) -> bool {
        let Some((_, l)) = self.loops.iter_mut().find(|l| l.0 == name) else { return false };
        for d in dts {
            l.remaining -= d;
        }
        true
    }

    /// Sets the roam's home (`State_Roam.spawnPosition`) of an animal that roamed before ours runs it.
    pub fn set_home(&mut self, r: &Rec, home: V3) {
        self.roam.get_or_insert_with(|| roam(r)).spawn = Some(home);
    }

    /// Runs ours for `method` of state `name`.
    pub fn run(&mut self, env: &mut impl AnimalEnv, r: &Rec, kind: Kind, name: &str, method: &str, dt: f32) -> Status {
        match (kind, method) {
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
            (Kind::Chase, m) => {
                let c = self.chase.get_or_insert_with(|| move_to(r));
                match m {
                    ".OnStateEnter" => c.enter(env),
                    ".OnStateUpdate" => c.update(env, dt),
                    _ => {
                        c.exit(env);
                        Status::NONE
                    }
                }
            }
            (Kind::Dead, m) => {
                let d = self.dead.get_or_insert_with(|| dead(r));
                match m {
                    ".OnStateEnter" => d.enter(env),
                    ".OnStateUpdate" => Status::NONE,
                    _ => {
                        d.exit(env);
                        Status::NONE
                    }
                }
            }
            (Kind::RandomIdle, m) => {
                let ri = self.random_idle.get_or_insert_with(|| random_idle(r));
                match m {
                    ".OnStateEnter" => ri.enter(env),
                    ".OnStateUpdate" => ri.update(env),
                    _ => {
                        ri.exit(env);
                        Status::NONE
                    }
                }
            }
            // the critter env's (host-run: `critter_states`)
            (Kind::Deactivate | Kind::Interested | Kind::StopIdle, _) => Status::NONE,
            (Kind::Flee | Kind::Startle, m) => {
                let slot = if kind == Kind::Flee { &mut self.flee } else { &mut self.startle };
                let fl = slot.get_or_insert_with(|| flee(r));
                match m {
                    ".OnStateEnter" => fl.enter(env),
                    ".OnStateUpdate" => fl.update(env),
                    _ => {
                        fl.exit(env);
                        Status::NONE
                    }
                }
            }
        }
    }
}
