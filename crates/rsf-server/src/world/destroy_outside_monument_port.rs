//! `DestroyOutsideMonument`: a combat entity gibbed once it leaves the monument it spawned in
//! (DestroyOutsideMonument.cs). Monuments are passed as `IsInBounds` closures in
//! `TerrainMeta.Path.Monuments` order. Breadth pass: unwired.

use rsf_physics::Vec3;

/// What the component asks of its owner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OutsideMonumentAction {
    /// `Invoke(DoOutsideMonument, 0.5)`.
    DestroySoon,
    /// `InvokeRandomized(CheckPosition, every, every, every * 0.1)`.
    CheckEvery { every: f32, jitter: f32 },
    /// `DoOutsideMonument`: `Kill(Gib)`.
    Gib,
    Nothing,
}

/// port: DestroyOutsideMonument.get_OurPos — the entity's `transform.position`.
#[crate::probe::hit]
pub fn our_pos(entity_position: Vec3) -> Vec3 {
    entity_position
}

/// port: DestroyOutsideMonument.GetOurMonument — the first monument whose bounds hold `pos`.
#[crate::probe::hit]
pub fn get_our_monument(pos: Vec3, monuments: &[&dyn Fn(Vec3) -> bool]) -> Option<usize> {
    monuments.iter().position(|in_bounds| in_bounds(pos))
}

/// port: DestroyOutsideMonument.OnEnable — finds its monument once; none: destroyed in 0.5 s.
#[crate::probe::hit]
pub fn on_enable(our_monument: &mut Option<usize>, pos: Vec3, monuments: &[&dyn Fn(Vec3) -> bool], check_every: f32) -> OutsideMonumentAction {
    if our_monument.is_none() {
        *our_monument = get_our_monument(pos, monuments);
    }
    if our_monument.is_none() {
        OutsideMonumentAction::DestroySoon
    } else {
        OutsideMonumentAction::CheckEvery { every: check_every, jitter: (f64::from(check_every) * 0.1) as f32 }
    }
}

/// port: DestroyOutsideMonument.CheckPosition — gibbed outside its monument's bounds.
/// TODO(exact): with no monument vanilla gibs then dereferences null (throws); ours gibs once.
#[crate::probe::hit]
pub fn check_position(our_monument_in_bounds: Option<bool>) -> OutsideMonumentAction {
    match our_monument_in_bounds {
        None | Some(false) => OutsideMonumentAction::Gib,
        Some(true) => OutsideMonumentAction::Nothing,
    }
}
