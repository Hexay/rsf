//! `RecyclerConfig` (the truth's powergridstages.json) and the rate a recycler runs at (Recycler.cs:546-608).

use bevy_ecs::prelude::*;
use serde_json::Value;

use super::grid::Grid;
use super::grid_queue::recycler_var;
use super::recycler_port::{GREEN, get_recycler_type};
use crate::base::flags::RESERVED11;
use crate::deployable::ctx;

/// `RecyclerConfig.RecyclerTypeConfig`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TypeConfig {
    pub recycler_type: i32,
    pub required_stage: i32,
    /// `None`: a truth dumped without them.
    pub rates: Option<Rates>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rates {
    pub efficiency: f32,
    pub duration: f32,
    pub efficiency_buff_stage: i32,
    pub powergrid_efficiency: f32,
    pub duration_buff_stage: i32,
    pub powergrid_duration: f32,
}

/// The dump's `recyclers` list.
pub fn parse(tree: &Value) -> Vec<TypeConfig> {
    let int = |v: &Value, k: &str| v.get(k)?.as_i64().and_then(|n| i32::try_from(n).ok());
    let float = |v: &Value, k: &str| v.get(k)?.as_f64().map(|x| x as f32);
    let rates = |v: &Value| {
        Some(Rates {
            efficiency: float(v, "efficiency")?,
            duration: float(v, "duration")?,
            efficiency_buff_stage: int(v, "efficiencyBuffPowergridStage")?,
            powergrid_efficiency: float(v, "powergridEfficiency")?,
            duration_buff_stage: int(v, "durationBuffPowergridStage")?,
            powergrid_duration: float(v, "powergridDuration")?,
        })
    };
    let one = |v: &Value| Some(TypeConfig { recycler_type: int(v, "recyclerType")?, required_stage: int(v, "requiredPowergridStageToUse")?, rates: rates(v) });
    tree.get("recyclers").and_then(Value::as_array).map_or_else(Vec::new, |a| a.iter().filter_map(one).collect())
}

/// `Powergrid.enabled`, on by default
pub(crate) fn enabled(world: &World) -> bool {
    world.get_resource::<Grid>().is_none_or(|g| g.conv.enabled)
}

/// port: Recycler.GetEffectivePowergridStage
#[crate::probe::hit]
pub fn effective_stage(world: &World, e: Entity) -> i32 {
    if enabled(world) { recycler_var(world, e, 0) } else { 0 }
}

/// port: Recycler.RequiresPowergrid
#[crate::probe::hit]
fn requires_powergrid(world: &World, e: Entity) -> bool {
    super::grid::recycler_config(world, get_recycler_type(world, e)).is_some_and(|c| c.required_stage > 0)
}

/// port: Recycler.GetRecyclerState — whether it is `Unpowered`.
#[crate::probe::hit]
pub fn is_unpowered(world: &World, e: Entity) -> bool {
    requires_powergrid(world, e) && enabled(world) && !ctx::has(world, e, RESERVED11)
}

/// port: Recycler.GetRecyclerStats — (efficiency, duration); `None` without them in the truth.
#[crate::probe::hit]
pub fn stats(world: &World, e: Entity) -> Option<(f32, f32)> {
    let ty = get_recycler_type(world, e);
    let r = super::grid::recycler_config(world, ty)?.rates?;
    let (on, stage) = (enabled(world), effective_stage(world, e));
    let full: i32 = world
        .get_resource::<crate::conn::convars::ConsoleVars>()
        .and_then(|v| v.get("powergrid.greenrecyclerfullefficiencystage")?.parse().ok())
        .unwrap_or(-1);
    let efficient = r.efficiency_buff_stage > 0
        && if ty != GREEN || full < 0 { on && stage >= r.efficiency_buff_stage } else { stage >= full };
    let fast = on && stage >= r.duration_buff_stage && r.duration_buff_stage > 0;
    Some((if efficient { r.powergrid_efficiency } else { r.efficiency }, if fast { r.powergrid_duration } else { r.duration }))
}
