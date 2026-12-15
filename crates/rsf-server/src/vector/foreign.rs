//! Bench wrappers over value-only ports in other crates: `#[invoker]` gives each a vector invoker
//! without a coverage bit, so the server's coverage never counts them as called.

use rsf_physics::{Quat, Vec3};

#[crate::probe::invoker("Bike.AngleDifference")]
fn angle_difference(a: f32, b: f32) -> f32 {
    rsf_vehicle::ground_parts::angle_difference(a, b)
}

#[crate::probe::invoker("FIMSpace.FEngineering.QToLocal")]
fn q_to_local(parent_rotation: Quat, world_rotation: Quat) -> Quat {
    rsf_vehicle::legs::q_to_local(parent_rotation, world_rotation)
}

#[crate::probe::invoker("VacuumBreather.QuaternionExtensions.Subtract")]
fn subtract(lhs: Quat, rhs: Quat) -> Quat {
    rsf_vehicle::pid::subtract(lhs, rhs)
}

#[crate::probe::invoker("UnityEngine.QuaternionEx.LookRotationForcedUp")]
fn look_rotation_forced_up(forward: Vec3, up: Vec3) -> Quat {
    rsf_unity::rot::look_rotation_forced_up(forward, up)
}

#[crate::probe::invoker("Rust.Ai.Gen2.Nav.RustNavigation.IsSaveOrLoadMessage")]
fn is_save_or_load_message(message: Option<String>) -> bool {
    rsf_nav::default_nav::is_save_or_load_message(message.as_deref())
}

#[crate::probe::invoker("SimpleShark.get_IsNpc")]
fn shark_is_npc() -> bool {
    rsf_ai::animal::shark::is_npc()
}

/// `LivestockGene` by its enum value.
pub(crate) fn gene_of(v: i32) -> Result<rsf_ai::livestock::Gene, String> {
    use rsf_ai::livestock::Gene;
    Ok(match v {
        0 => Gene::Dung,
        1 => Gene::Longevity,
        2 => Gene::Yield,
        3 => Gene::Fertility,
        4 => Gene::Hardiness,
        _ => return Err(format!("gene {v}: not a LivestockGene")),
    })
}
