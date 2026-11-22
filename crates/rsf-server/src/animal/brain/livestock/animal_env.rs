//! `AnimalEnv` for the livestock host: the shared animal host's (brain/env.rs: agent, montages,
//! draws, layers) as is.

use rsf_ai::agent::DestParams;
use rsf_ai::agent::burst::Quat;
use rsf_ai::animal::env::{AnimalEnv, Gait, MontageId};
use rsf_ai::math::V3;
use rsf_ai::montage::Clip;

use super::host::Ls;

macro_rules! to_host {
    ($($name:ident($($a:ident: $t:ty),*) -> $r:ty;)*) => {
        $(fn $name(&mut self $(, $a: $t)*) -> $r {
            AnimalEnv::$name(&mut self.h $(, $a)*)
        })*
    };
}

impl AnimalEnv for Ls {
    fn now(&self) -> f64 {
        self.h.now
    }

    to_host! {
        draw_range(site: &'static str, min: f32, max: f32) -> f32;
        draw_int(site: &'static str, min: i32, max: i32) -> i32;
        draw_value(site: &'static str) -> f32;
        position() -> V3;
        roam_reset() -> ();
        nav_position() -> V3;
        donut_points(center: V3, max_radius: f32, min_radius: f32, angle: f32, count: i32) -> Option<Vec<V3>>;
        shuffled(points: Vec<V3>) -> Option<Vec<V3>>;
        favored_terrain(p: V3) -> bool;
        water_depth(p: V3) -> f32;
        sample_position(p: V3, max_distance: f32) -> Option<V3>;
        can_swim() -> bool;
        in_water(p: V3) -> bool;
        set_destination(p: V3, auto_braking: bool, d: DestParams) -> bool;
        set_speed_ratio(ratio: f32, min: Gait, max: Gait) -> ();
        has_path() -> bool;
        reset_path() -> ();
        play_montage(clip: &Clip, speed: f32, pause_agent: bool) -> MontageId;
        montage_playing(id: MontageId) -> bool;
        stop_montage(id: MontageId, interrupt: bool) -> ();
        find_target() -> Option<u64>;
        find_target_position() -> Option<V3>;
        clear_target() -> ();
        invoke_bite(delay: Option<f32>) -> ();
        cancel_bite() -> ();
        rotation() -> Quat;
        set_rotation(q: Quat) -> ();
        angular_speed() -> f32;
        death_hit() -> Option<V3>;
        agent_speed() -> f32;
        gait_speed(gait: Gait) -> f32;
        forward() -> V3;
        swimming() -> bool;
        play_root_motion(clip: &Clip) -> MontageId;
        invoke_ragdoll(delay: f32) -> ();
        start_ragdoll() -> ();
    }
}
