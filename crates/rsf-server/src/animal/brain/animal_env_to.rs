//! `AnimalEnv` for a host wrapping the animal host (`Host`, env.rs): every leaf as `Host`'s.

/// `animal_env_to_host!(Type, field)`: `impl AnimalEnv for Type`, each leaf `Host`'s via `self.field`.
macro_rules! animal_env_to_host {
    ($ty:ty, $f:ident) => {
        impl rsf_ai::animal::env::AnimalEnv for $ty {
            fn now(&self) -> f64 {
                self.$f.now
            }

            $crate::animal::brain::animal_env_to::to_host! { $f;
                draw_range(site: &'static str, min: f32, max: f32) -> f32;
                draw_int(site: &'static str, min: i32, max: i32) -> i32;
                draw_value(site: &'static str) -> f32;
                recorded(site: &'static str) -> bool;
                position() -> rsf_ai::math::V3;
                roam_reset() -> ();
                nav_position() -> rsf_ai::math::V3;
                donut_points(center: rsf_ai::math::V3, max_radius: f32, min_radius: f32, angle: f32, count: i32) -> Option<Vec<rsf_ai::math::V3>>;
                shuffled(points: Vec<rsf_ai::math::V3>) -> Option<Vec<rsf_ai::math::V3>>;
                favored_terrain(p: rsf_ai::math::V3) -> bool;
                water_depth(p: rsf_ai::math::V3) -> f32;
                sample_position(p: rsf_ai::math::V3, max_distance: f32) -> Option<rsf_ai::math::V3>;
                can_swim() -> bool;
                in_water(p: rsf_ai::math::V3) -> bool;
                set_destination(p: rsf_ai::math::V3, auto_braking: bool, d: rsf_ai::agent::DestParams) -> bool;
                set_speed_ratio(ratio: f32, min: rsf_ai::animal::env::Gait, max: rsf_ai::animal::env::Gait) -> ();
                has_path() -> bool;
                reset_path() -> ();
                play_montage(clip: &rsf_ai::montage::Clip, speed: f32, pause_agent: bool) -> rsf_ai::animal::env::MontageId;
                montage_playing(id: rsf_ai::animal::env::MontageId) -> bool;
                stop_montage(id: rsf_ai::animal::env::MontageId, interrupt: bool) -> ();
                find_target() -> Option<u64>;
                find_target_position() -> Option<rsf_ai::math::V3>;
                clear_target() -> ();
                invoke_bite(delay: Option<f32>) -> ();
                cancel_bite() -> ();
                rotation() -> rsf_ai::agent::burst::Quat;
                set_rotation(q: rsf_ai::agent::burst::Quat) -> ();
                angular_speed() -> f32;
                death_hit() -> Option<rsf_ai::math::V3>;
                agent_speed() -> f32;
                gait_speed(gait: rsf_ai::animal::env::Gait) -> f32;
                forward() -> rsf_ai::math::V3;
                swimming() -> bool;
                play_root_motion(clip: &rsf_ai::montage::Clip) -> rsf_ai::animal::env::MontageId;
                invoke_ragdoll(delay: f32) -> ();
                start_ragdoll() -> ();
            }
        }
    };
}

macro_rules! to_host {
    ($f:ident; $($name:ident($($a:ident: $t:ty),*) -> $r:ty;)*) => {
        $(fn $name(&mut self $(, $a: $t)*) -> $r {
            rsf_ai::animal::env::AnimalEnv::$name(&mut self.$f $(, $a)*)
        })*
    };
}

pub(crate) use {animal_env_to_host, to_host};
