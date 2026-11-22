//! The livestock states' bodies, built from the prefab record over the classes' defaults, run per
//! kind. A kind without one returns `None` (the host records it; trace.rs lists it).

use rsf_ai::animal::chase::Flee;
use rsf_ai::animal::critter_states::RandomIdle;
use rsf_ai::animal::env::{AnimalEnv, MontageId, WaterAvoidance};
use rsf_ai::animal::states::Roam;
use rsf_ai::fsm::Status;
use rsf_ai::livestock_fsm::consume_state::{ConsumeAtLocation, Consumes};
use rsf_ai::livestock_fsm::graph::Kind;
use rsf_ai::livestock_fsm::motion::{FriskyCanter, HerdFlee};
use rsf_ai::livestock_fsm::BaseStateEnv;
use rsf_ai::livestock_fsm::states::{GetUp, LivestockRoam, RaiseHead, Rest, StayNearMother};
use rsf_ai::montage::Clip;

use super::host::Ls;
use super::prefab::LsPrefab;
use super::reactions::Reactions;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Enter,
    Update,
    Exit,
}

impl Method {
    pub fn label(self, k: Kind) -> String {
        let m = match self {
            Method::Enter => "OnStateEnter",
            Method::Update => "OnStateUpdate",
            Method::Exit => "OnStateExit",
        };
        format!("{k:?}.{m}")
    }
}

pub struct Bodies {
    pub idle: RandomIdle,
    pub roam: Roam,
    pub graze: ConsumeAtLocation,
    pub drink: ConsumeAtLocation,
    pub rest: Rest,
    pub get_up: GetUp,
    pub return_to_herd: StayNearMother,
    pub stay_near_mother: StayNearMother,
    pub frisky: FriskyCanter,
    pub flee: HerdFlee,
    pub food_search: Option<Clip>,
    pub kick: Option<Clip>,
    pub canter_turn: bool,
    pub react: Reactions,
    /// The playing `State_PlayAnimation`'s montage (GetUp, foodSearch).
    pub anim: Option<MontageId>,
}

fn consume(p: &LsPrefab, field: &str, kind: Consumes) -> ConsumeAtLocation {
    let mut c = ConsumeAtLocation::new(kind);
    let k = |s: &str| format!("{field}.{s}");
    c.distance_range = p.range(&k("distanceRange")).unwrap_or(c.distance_range);
    c.duration_range = p.range(&k("durationRange")).unwrap_or(c.duration_range);
    c.min_speed = p.int(&k("minSpeed")).unwrap_or(c.min_speed);
    c.max_speed = p.int(&k("maxSpeed")).unwrap_or(c.max_speed);
    c.post_animation_duration = p.f(&k("postAnimationDuration")).unwrap_or(c.post_animation_duration);
    c
}

fn companion(p: &LsPrefab, field: &str, herd: bool) -> StayNearMother {
    let mut s = StayNearMother::new(herd);
    let k = |x: &str| format!("{field}.{x}");
    s.min_speed = p.int(&k("minSpeed")).unwrap_or(s.min_speed);
    s.max_speed = p.int(&k("maxSpeed")).unwrap_or(s.max_speed);
    s.dependent_max_speed = p.int(&k("dependentMaxSpeed")).unwrap_or(s.dependent_max_speed);
    s.full_speed_distance = p.f(&k("fullSpeedDistance")).unwrap_or(s.full_speed_distance);
    s.reunited_distance = p.f(&k("reunitedDistance")).unwrap_or(s.reunited_distance);
    s.return_timeout = p.f(&k("returnTimeout")).unwrap_or(s.return_timeout);
    s.retry_delay = p.f(&k("retryDelay")).unwrap_or(s.retry_delay);
    s
}

fn flee(p: &LsPrefab) -> HerdFlee {
    let d = Flee::default();
    let base = Flee {
        desired_distance: p.f("flee.desiredDistance").unwrap_or(d.desired_distance),
        distance: p.f("flee.distance").unwrap_or(d.distance),
        gait: p.int("flee.speed").unwrap_or(d.gait),
        max_attempts: p.int("flee.maxAttempts").unwrap_or(d.max_attempts),
        water: p.int("flee.waterAvoidance").map_or(d.water, |w| WaterAvoidance::from_i64(i64::from(w))),
        clear_target_on_exit: p.flag("flee.clearSensesTargetOnExit").unwrap_or(d.clear_target_on_exit),
        ..d
    };
    let mut f = HerdFlee::new(base);
    f.keep_running_within = p.f("flee.keepRunningWithin").unwrap_or(f.keep_running_within);
    f.max_persistence = p.f("flee.maxPersistence").unwrap_or(f.max_persistence);
    f.startle_distance = p.f("flee.startleDistance").unwrap_or(f.startle_distance);
    f
}

impl Bodies {
    pub fn of(p: &LsPrefab) -> Self {
        let mut roam = Roam::default();
        roam.distance = p.range("roam.distanceRange").unwrap_or(roam.distance);
        roam.home_radius = p.f("roam.homeRadius").unwrap_or(roam.home_radius);
        roam.min_speed = p.int("roam.minSpeed").unwrap_or(roam.min_speed);
        roam.max_speed = p.int("roam.maxSpeed").unwrap_or(roam.max_speed);
        roam.use_min_for_min_speed = p.flag("roam.useDistanceRangeMinforMinSpeed").unwrap_or(false);
        roam.water = WaterAvoidance::from_i64(i64::from(p.int("roam.waterAvoidance").unwrap_or(0)));
        let mut rest = Rest::default();
        rest.resting_pose = p.flag("rest.hasRestingPose").unwrap_or(rest.resting_pose);
        rest.duration_range = p.range("rest.durationRange").unwrap_or(rest.duration_range);
        rest.night_scale = p.f("rest.nightScale").unwrap_or(rest.night_scale);
        rest.stand_up_duration = p.f("rest.standUpDuration").unwrap_or(rest.stand_up_duration);
        let get_up = GetUp { scramble_from_sleep: p.clip("getUp.scrambleFromSleep"), scramble_from_rest: p.clip("getUp.scrambleFromRest"), animation: None };
        let mut frisky = FriskyCanter::default();
        frisky.frisky_canter = p.flag("friskyCanter.hasFriskyCanter").unwrap_or(frisky.frisky_canter);
        frisky.standoff = p.f("friskyCanter.standoff").unwrap_or(frisky.standoff);
        frisky.wander_range = p.range("friskyCanter.wanderRange").unwrap_or(frisky.wander_range);
        frisky.max_duration = p.f("friskyCanter.maxDuration").unwrap_or(frisky.max_duration);
        let m = &mut frisky.mover;
        m.gait = p.int("friskyCanter.speed").unwrap_or(m.gait);
        m.succeed_at_destination = p.flag("friskyCanter.succeedWhenDestinationIsReached").unwrap_or(m.succeed_at_destination);
        m.stop_at_destination = p.flag("friskyCanter.stopAtDestination").unwrap_or(m.stop_at_destination);
        m.acceleration = p.f("friskyCanter.accelerationOverride").unwrap_or(m.acceleration);
        m.deceleration = p.f("friskyCanter.decelerationOverride").unwrap_or(m.deceleration);
        m.stopping_distance = p.f("friskyCanter.stoppingDistanceOverride").unwrap_or(m.stopping_distance);
        Self {
            idle: RandomIdle { clips: p.clips("randomIdle.animations.*"), anim: None },
            roam,
            graze: consume(p, "graze", Consumes::Graze),
            drink: consume(p, "drink", Consumes::Drink),
            rest,
            get_up,
            return_to_herd: companion(p, "returnToHerd", true),
            stay_near_mother: companion(p, "stayNearMother", false),
            frisky,
            flee: flee(p),
            food_search: p.clip("foodSearch.Animation"),
            // RootMotionData fields: HasAnimation reads the in-place clip, HasTurnAnimation any turn's presence
            kick: p.clip("kick.Animation.inPlaceAnimation"),
            canter_turn: ["TurnLeft", "TurnRight", "TurnAbout"].iter().any(|t| p.fields.contains_key(&format!("turnCantering.{t}.name"))),
            react: Reactions::new(p),
            anim: None,
        }
    }

    pub fn food_search_has_animation(&self) -> bool {
        self.food_search.is_some()
    }

    pub fn kick_has_animation(&self) -> bool {
        self.kick.is_some()
    }

    pub fn canter_turn_has_animation(&self) -> bool {
        self.canter_turn
    }

    /// `State_PlayAnimation`'s exit (`PlayAnimationBase.OnStateExit`): the montage stops.
    fn stop_anim(&mut self, env: &mut Ls) {
        if let Some(a) = self.anim.take() {
            env.stop_montage(a, true);
        }
    }

    /// Kind `k`'s `m`; `None` = no body ported.
    pub fn run(&mut self, env: &mut Ls, k: Kind, m: Method, dt: f32) -> Option<Status> {
        use Method::*;
        let s = match (k, m) {
            (Kind::Nothing, _) | (Kind::RaiseHead, Exit) => Status::NONE,
            (Kind::RandomIdle, Enter) => self.idle.enter(env),
            (Kind::RandomIdle, Update) => self.idle.update(env),
            (Kind::RandomIdle, Exit) => {
                self.idle.exit(env);
                Status::NONE
            }
            (Kind::Roam, Enter) => {
                self.roam.spawn = Some(LivestockRoam::home_position(env));
                self.roam.enter(env)
            }
            (Kind::Roam, Update) => self.roam.update(env),
            (Kind::Roam, Exit) => {
                self.roam.exit(env);
                Status::NONE
            }
            (Kind::Graze | Kind::Drink, _) => {
                let c = if k == Kind::Graze { &mut self.graze } else { &mut self.drink };
                consume_run(c, env, m)
            }
            (Kind::Rest, Enter) => self.rest.enter(env),
            (Kind::Rest, Update) => self.rest.update(env, dt),
            (Kind::Rest, Exit) => {
                self.rest.exit(env);
                Status::NONE
            }
            (Kind::GetUp, Enter) => {
                let mind = env.mind;
                let s = self.get_up.enter(env, &mind);
                self.anim = env.take_anim();
                s
            }
            (Kind::GetUp, Update) => {
                env.put_anim(self.anim);
                let s = self.get_up.update(env, dt);
                self.anim = env.take_anim();
                s
            }
            (Kind::GetUp | Kind::FoodSearch, Exit) => {
                self.stop_anim(env);
                Status::NONE
            }
            (Kind::RaiseHead, Enter) => RaiseHead::enter(env),
            (Kind::RaiseHead, Update) => RaiseHead::update(env),
            (Kind::ReturnToHerd | Kind::StayNearMother, _) => {
                let c = if k == Kind::ReturnToHerd { &mut self.return_to_herd } else { &mut self.stay_near_mother };
                companion_run(c, env, m)
            }
            (Kind::FriskyCanter, Enter) => self.frisky.enter(env),
            (Kind::FriskyCanter, Update) => self.frisky.update(env, dt),
            (Kind::FriskyCanter, Exit) => {
                self.frisky.exit(env);
                Status::NONE
            }
            (Kind::Flee, Enter) => self.flee.enter(env),
            (Kind::Flee, Update) => self.flee.update(env, dt),
            (Kind::Flee, Exit) => {
                self.flee.exit(env);
                Status::NONE
            }
            (Kind::TurnAndRun, _) => self.react.turn_and_run(env, m, dt),
            (Kind::FoodSearch, Enter) => {
                let clip = self.food_search.clone();
                let s = env.play_animation_enter(clip.as_ref());
                self.anim = env.take_anim();
                s
            }
            (Kind::FoodSearch, Update) => {
                env.put_anim(self.anim);
                let s = env.play_animation_update(dt);
                self.anim = env.take_anim();
                s
            }
            _ => return None,
        };
        Some(s)
    }
}

fn consume_run(c: &mut ConsumeAtLocation, env: &mut Ls, m: Method) -> Status {
    match m {
        Method::Enter => {
            let mut mind = env.mind;
            let s = c.enter(env, &mut mind);
            env.mind = mind;
            s
        }
        Method::Update => c.update(env),
        Method::Exit => {
            c.exit(env);
            Status::NONE
        }
    }
}

fn companion_run(c: &mut StayNearMother, env: &mut Ls, m: Method) -> Status {
    match m {
        Method::Enter => c.enter(env),
        Method::Update => c.update(env),
        Method::Exit => {
            let mut mind = env.mind;
            c.exit(env, &mut mind);
            env.mind = mind;
            Status::NONE
        }
    }
}
