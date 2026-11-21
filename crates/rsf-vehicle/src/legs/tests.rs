use rsf_unity::unity as u;

use super::animator::LegsAnimator;
use super::config::{Calibrate, Config, GlueMode, RaycastStyle};
use super::muscle::Motor;
use super::{Hit, LegsEnv, Quat, TriggerInteraction, Vec3};

/// Flat ground at `y = floor`; Unity built-ins as plain f32 math (tests check structure, not bits).
struct Flat {
    floor: f32,
    casts: usize,
}

impl LegsEnv for Flat {
    fn delta_time(&self) -> f32 {
        1.0 / 30.0
    }
    fn time(&self) -> f32 {
        1.0
    }
    fn unscaled_time(&self) -> f32 {
        1.0
    }
    fn linecast(&mut self, from: Vec3, to: Vec3, _mask: i32, _t: TriggerInteraction) -> Option<Hit> {
        self.casts += 1;
        if from.y < self.floor || to.y > self.floor {
            return None;
        }
        let k = (from.y - self.floor) / (from.y - to.y);
        Some(Hit { point: from + (to - from) * k, normal: Vec3::UP, collider: Some(1) })
    }
    fn sphere_cast(&mut self, _o: Vec3, _r: f32, _d: Vec3, _dist: f32, _m: i32, _t: TriggerInteraction) -> Option<Hit> {
        None
    }
    fn body_velocity(&mut self) -> Option<Vec3> {
        Some(Vec3::ZERO)
    }
    fn u_lerp_unclamped(&self, a: f32, b: f32, t: f32) -> f32 {
        a + (b - a) * t
    }
    fn u_smooth_damp(&self, _c: f32, target: f32, _v: &mut f32, _s: f32, _m: f32, _dt: f32) -> f32 {
        target
    }
    fn u_smooth_damp_v(&self, _c: Vec3, target: Vec3, _v: &mut Vec3, _s: f32, _m: f32, _dt: f32) -> Vec3 {
        target
    }
    fn u_lerp_v(&self, a: Vec3, b: Vec3, t: f32) -> Vec3 {
        a + (b - a) * t.clamp(0.0, 1.0)
    }
    fn u_lerp_unclamped_v(&self, a: Vec3, b: Vec3, t: f32) -> Vec3 {
        a + (b - a) * t
    }
    fn u_slerp_v(&self, a: Vec3, b: Vec3, t: f32) -> Vec3 {
        self.u_lerp_v(a, b, t)
    }
    fn u_slerp_unclamped_v(&self, a: Vec3, b: Vec3, t: f32) -> Vec3 {
        self.u_lerp_unclamped_v(a, b, t)
    }
    fn u_project_on_plane(&self, v: Vec3, n: Vec3) -> Vec3 {
        v - n * u::dot_v(v, n)
    }
    fn u_lerp_unclamped_q(&self, _a: Quat, b: Quat, _t: f32) -> Quat {
        b
    }
    fn u_slerp_unclamped_q(&self, _a: Quat, b: Quat, _t: f32) -> Quat {
        b
    }
}

fn cfg() -> Config {
    Config::horse().unwrap_or_else(|| panic!("data/legs/ridablehorse.json parses"))
}

fn horse() -> LegsAnimator {
    LegsAnimator::new(cfg())
}

#[test]
fn horse_config_matches_the_dump() {
    let c = cfg();
    assert_eq!(c.legs.len(), 2);
    assert_eq!(c.extra_hips_hubs.len(), 1);
    assert_eq!(c.calibrate, Calibrate::Calibrate);
    assert_eq!(c.raycast_style, RaycastStyle::StraightDown);
    assert!(!c.flags.use_gluing && c.flags.disable_custom_modules && !c.spherecast);
    assert_eq!(c.legs[0].opposite_leg_index, 1);
    assert_eq!(c.f.cast_distance, 1.5);
    assert!(c.setup_pose.main_hips.and_then(|p| p.source).is_some());
}

#[test]
fn start_initializes_with_first_leg_length_scale() {
    let mut a = horse();
    let mut env = Flat { floor: 0.0, casts: 0 };
    a.start(&mut env);
    assert!(a.legs_initialized && a.allow_update);
    assert!(a.hips_hubs_using);
    let len = a.leg_limb_length(0);
    assert!((a.final_scale_reference - len / a.sk.lossy_scale(a.base()).x.max(0.001)).abs() < 1e-6);
    // `GlueBlend` is 0 with UseGluing off and both legs belong to the main hips (spine_3 holds none).
    assert_eq!(a.glue_blend(), 0.0);
    assert_eq!(a.hips_setup.child_legs.len() + a.hips_hubs[0].child_legs.len(), 2);
}

#[test]
fn a_frame_casts_one_ray_per_leg_and_writes_the_hips() {
    let mut a = horse();
    let mut env = Flat { floor: 0.0, casts: 0 };
    a.start(&mut env);
    a.user_set_is_grounded(true);
    a.update(&mut env);
    a.late_update(&mut env);
    assert_eq!(env.casts, 2);
    assert!(a.legs.iter().all(|l| l.raycast_hitted));
    let p = a.sk.position(a.cfg.hips);
    assert!(p.x.is_finite() && p.y.is_finite() && p.z.is_finite());
    assert_eq!(a.glue_mode_executed, GlueMode::Moving);
}

#[test]
fn no_ground_detaches_and_keeps_the_animated_ankle() {
    let mut a = horse();
    let mut env = Flat { floor: -100.0, casts: 0 };
    a.start(&mut env);
    a.user_set_is_grounded(true);
    a.update(&mut env);
    a.late_update(&mut env);
    for l in &a.legs {
        assert!(!l.raycast_hitted);
        assert_eq!(l.leg_ground_hit, Hit::default());
    }
}

#[test]
fn disabled_component_skips_both_updates() {
    let mut a = horse();
    let mut env = Flat { floor: 0.0, casts: 0 };
    a.start(&mut env);
    a.on_disable();
    a.update(&mut env);
    a.late_update(&mut env);
    assert_eq!(env.casts, 0);
    assert!(a.legs_was_disabled);
}

#[test]
fn prepare_values_refreshes_ik_weight_on_blend_change() {
    let mut a = horse();
    let mut env = Flat { floor: 0.0, casts: 0 };
    a.start(&mut env);
    a.protected_blend = 0.5;
    a.prepare_values(0.0);
    assert!(a.last_main_blend_changed);
    assert_eq!(a.legs[0].ik.ik_weight, 0.5 * a.legs[0].cfg.leg_blend_weight);
    a.prepare_values(0.0);
    assert!(!a.last_main_blend_changed);
}

#[test]
fn motor_settles_on_its_target() {
    let mut m = Motor::default();
    let mut x = 0.0;
    for _ in 0..600 {
        m.update(1.0 / 60.0, x, 1.0, 10000.0, 5000.0, 10.0, 0.2);
        x = m.out_value;
    }
    assert!((x - 1.0).abs() < 1e-3, "{x}");
}
