//! The state bodies' serialized fields (`<field>.<key>` in the prefab record) over the classes'
//! defaults, for [`super::bodies::Bodies::of`].

use rsf_ai::animal::chase::Flee;
use rsf_ai::animal::env::WaterAvoidance;
use rsf_ai::livestock_fsm::consume_state::{ConsumeAtLocation, Consumes};
use rsf_ai::livestock_fsm::follow::{CuriousFollow, Follow};
use rsf_ai::livestock_fsm::motion::HerdFlee;
use rsf_ai::livestock_fsm::states::StayNearMother;

use super::prefab::LsPrefab;

pub(super) fn consume(p: &LsPrefab, field: &str, kind: Consumes) -> ConsumeAtLocation {
    let mut c = ConsumeAtLocation::new(kind);
    let k = |s: &str| format!("{field}.{s}");
    c.distance_range = p.range(&k("distanceRange")).unwrap_or(c.distance_range);
    c.duration_range = p.range(&k("durationRange")).unwrap_or(c.duration_range);
    c.min_speed = p.int(&k("minSpeed")).unwrap_or(c.min_speed);
    c.max_speed = p.int(&k("maxSpeed")).unwrap_or(c.max_speed);
    c.post_animation_duration = p.f(&k("postAnimationDuration")).unwrap_or(c.post_animation_duration);
    c
}

pub(super) fn companion(p: &LsPrefab, field: &str, herd: bool) -> StayNearMother {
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

fn follow_over(p: &LsPrefab, field: &str, d: Follow) -> Follow {
    let k = |x: &str| format!("{field}.{x}");
    let (min_speed, max_speed) = (p.int(&k("minSpeed")).unwrap_or(d.min_speed), p.int(&k("maxSpeed")).unwrap_or(d.max_speed));
    Follow { min_speed, max_speed, ideal_distance: p.f(&k("idealDistance")).unwrap_or(d.ideal_distance), lane_width: p.f(&k("laneWidth")).unwrap_or(d.lane_width), ..d }
}

pub(super) fn follow(p: &LsPrefab) -> Follow {
    follow_over(p, "follow", Follow::default())
}

pub(super) fn curious_follow(p: &LsPrefab) -> CuriousFollow {
    let d = CuriousFollow::default();
    CuriousFollow { follow: follow_over(p, "curiousFollow", d.follow.clone()), retry_delay: p.f("curiousFollow.retryDelay").unwrap_or(d.retry_delay), ..d }
}

pub(super) fn flee(p: &LsPrefab) -> HerdFlee {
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
