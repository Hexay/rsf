//! IOEntity's fluid side: gravity between handles (`AllowLiquidPassthrough`, `FindGravitySource`)
//! and the virtual predicates the fluid classes override.

use crate::graph::{Io, IoType, RESERVED6, RESERVED8};
use crate::kind::Kind;

pub use rsf_unity::arr::rotate;

/// `transform.TransformPoint(local)` of a root with unit scale.
pub fn transform_point(io: &Io, id: u64, local: [f32; 3]) -> [f32; 3] {
    use rsf_unity::arr::{arr, quat4, vec3};
    let n = io.n(id);
    let root = rsf_unity::unity::transform::Local { position: vec3(n.pos), rotation: quat4(n.rot), scale: rsf_physics::Vec3::ONE };
    arr(rsf_unity::unity::transform::transform_point(&[root], vec3(local)))
}

/// `IsGravitySource`.
pub fn is_gravity_source(io: &Io, id: u64) -> bool {
    matches!(io.n(id).kind, Kind::Liquid(_) | Kind::FluidSwitch(_))
}

/// `DisregardGravityRestrictionsOnLiquid` (LiquidContainer: while it has power; FluidSwitch:
/// while its pump is powered).
pub fn disregard_gravity(io: &Io, id: u64) -> bool {
    match io.n(id).kind {
        Kind::Liquid(_) => io.n(id).has(RESERVED8),
        Kind::FluidSwitch(_) => io.n(id).has(RESERVED6),
        _ => false,
    }
}

/// `BlockFluidDraining`.
pub fn block_fluid_draining(io: &Io, id: u64) -> bool {
    match &io.n(id).kind {
        Kind::Liquid(_) => true,
        Kind::Sprinkler(s) => s.fuel_source.is_some(),
        _ => false,
    }
}

/// `AllowLiquidPassthrough` (`LiquidPassthroughGravityThreshold` = 1 for every ported class; a
/// FluidSwitch that is off passes nothing).
pub fn allow_liquid_passthrough(io: &Io, id: u64, from: u64, source_world: [f32; 3]) -> bool {
    if matches!(io.n(id).kind, Kind::FluidSwitch(_)) && !io.n(id).is_on() {
        return false;
    }
    if disregard_gravity(io, from) || disregard_gravity(io, id) {
        return true;
    }
    let Some(h) = io.n(id).inputs.first().map(|s| s.handle) else { return false };
    let num = source_world[1] - transform_point(io, id, h)[1];
    num > 0.0 || num.abs() < 1.0
}

/// The world position of `id`'s first output handle.
fn out0(io: &Io, id: u64) -> [f32; 3] {
    transform_point(io, id, io.n(id).outputs.first().map(|s| s.handle).unwrap_or_default())
}

/// `FindGravitySource(ref worldHandlePosition, depth, ignoreSelf)`.
pub fn find_gravity_source(io: &Io, id: u64, depth: i32, ignore_self: bool) -> Option<(u64, [f32; 3])> {
    if depth <= 0 {
        return None;
    }
    if !ignore_self && is_gravity_source(io, id) {
        return Some((id, out0(io, id)));
    }
    for (k, s) in io.n(id).inputs.iter().enumerate() {
        if s.ty != IoType::Fluidic {
            continue;
        }
        let Some(up) = io.connected(id, k, true) else { continue };
        if io.n(up).outputs.get(s.connected_to_slot as usize).is_none_or(|o| o.ty != IoType::Fluidic) {
            continue;
        }
        if is_gravity_source(io, up) {
            return Some((up, out0(io, up)));
        }
        if let Some((g, _)) = find_gravity_source(io, up, depth - 1, false) {
            return Some((g, out0(io, g)));
        }
    }
    None
}

/// `inputs[slot].type` of the entity an output feeds (an out-of-range slot reads as not fluid).
pub fn input_type(io: &Io, id: u64, slot: i32) -> Option<IoType> {
    io.n(id).inputs.get(usize::try_from(slot).ok()?).map(|s| s.ty)
}
