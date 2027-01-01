//! `State_StayInCover`: crouched where its target can't see it, facing where the target would come from.

use super::target::TargetEnv;
use crate::fsm::Status;
use crate::math::{self, V3};

/// port: Rust.Ai.Gen2.State_StayInCover.OnStateEnter
pub fn enter(env: &mut impl TargetEnv) -> Status {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.State_StayInCover.OnStateEnter");
    if env.find_target().is_none() {
        return Status::FAILURE;
    }
    let at = env.owner_position();
    let eyes = env.target_lkp(true, false, true);
    if let Some(lkp) = eyes
        && [1.1, 0.1].into_iter().any(|up| env.can_be_seen_at_from(math::add(at, [0.0, up, 0.0]), lkp))
    {
        return Status::FAILURE;
    }
    env.set_crouching(true);
    if let Some(lkp) = env.target_lkp(false, false, true)
        && let Some(d) = approach(lkp, at, |lkp| first_corner(env, lkp))
    {
        env.set_override_direction(Some(d));
    }
    if env.override_direction().is_none()
        && let [.., a, b] = env.last_valid_path()[..]
    {
        let walked = env.nav_to_world_dir(math::normalized(math::sub(b, a)));
        let to_target = math::normalized(math::sub(eyes.unwrap_or_default(), env.eye_position()));
        env.set_override_direction(Some(if math::dot(walked, to_target) < 0.0 { to_target } else { walked }));
    }
    Status::NONE
}

/// Toward the first corner of the path to the target, when that is near.
pub fn approach(lkp: V3, at: V3, first_corner: impl FnOnce(V3) -> Option<V3>) -> Option<V3> {
    if math::distance(lkp, at) >= 40.0 || (lkp[1] - at[1]).abs() >= 10.0 {
        return None;
    }
    Some(math::normalized(math::sub(first_corner(lkp)?, at)))
}

fn first_corner(env: &mut impl TargetEnv, lkp: V3) -> Option<V3> {
    let goal = env.world_to_nav(lkp);
    let goal = env.sample_position(goal, 3.5)?;
    let corner = *env.calculate_path(goal)?.corners.get(1)?;
    Some(env.nav_to_world(corner))
}

/// port: Rust.Ai.Gen2.State_StayInCover.OnStateExit
pub fn exit(env: &mut impl TargetEnv) {
    rsf_vectors::cover::hit("Rust.Ai.Gen2.State_StayInCover.OnStateExit");
    env.set_crouching(false);
    env.set_override_direction(None);
}
