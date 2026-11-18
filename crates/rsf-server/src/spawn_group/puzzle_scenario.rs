//! Scenario hooks of radiation-reset puzzles: `rsf.dumpev`'s `PuzzleReset` lines (tools/tap
//! ScenarioPuzzle.cs, same tokens) and `rsf.set` of the timer fields on the carrier.

use bevy_ecs::prelude::*;

use super::puzzle::PuzzleOf;
use super::puzzle_rad::{RadiationZone, contents};
use super::puzzle_tick::Timer;
use crate::metabolism::radiation::Zone;
use crate::truth::radiation::Shape;

fn x(v: f32) -> String {
    format!("0x{:08x}", v.to_bits())
}

fn b(v: bool) -> &'static str {
    if v { "True" } else { "False" }
}

fn tier(world: &World, z: &Zone, amount: f32, active: bool) -> String {
    let Shape::Sphere(r) = z.v.shape else { return "-".into() };
    let n = if active { contents(world, z).len() } else { 0 };
    format!("{} {} {} {n}", x(amount), x(r), x(z.v.min_local_height.unwrap_or(0.0)))
}

/// One line per carrier of a `radiationReset` puzzle that is counting (entered, elapsed or
/// radiating: older captures have none), by net id, after the entity lines.
pub fn dump_lines(world: &mut World) -> Vec<String> {
    let mut q = world.query::<(&PuzzleOf, &crate::entity::Networkable)>();
    let mut carriers: Vec<(u64, Entity)> = q.iter(world).map(|(p, n)| (n.id.0, p.0)).collect();
    carriers.sort_unstable_by_key(|c| c.0);
    let mut out = Vec::new();
    for (id, sender) in carriers {
        let Some(t) = world.get::<Timer>(sender).filter(|t| t.cfg.radiation_reset && (t.has_entered || t.elapsed > 0.0 || t.last_rad > 0.0)) else { continue };
        let head = format!("{id} PuzzleReset {} {} {} {}", x(t.last_rad), x(t.elapsed), x(t.empty_with_rads), b(t.has_entered));
        let zone = world.get::<RadiationZone>(sender).map_or_else(
            || "-".into(),
            |z| format!("{} {} {}", b(z.active), tier(world, &z.inner, z.overrides[0], z.active), tier(world, &z.outer, z.overrides[1], z.active)),
        );
        out.push(format!("{head} {zone}"));
    }
    out
}

/// `rsf.set <carrier> resetTimeElapsed|hasPlayerEnteredRange <v>`; `None`: not a puzzle field.
pub fn set(world: &mut World, carrier: Entity, field: &str, value: &str) -> Option<bool> {
    if !matches!(field, "resetTimeElapsed" | "hasPlayerEnteredRange") {
        return None;
    }
    let sender = world.get::<PuzzleOf>(carrier)?.0;
    let mut t = world.get_mut::<Timer>(sender)?;
    match field {
        "resetTimeElapsed" => match value.parse::<f32>() {
            Ok(v) => t.elapsed = v,
            Err(_) => return Some(false),
        },
        _ => t.has_entered = value == "1" || value.eq_ignore_ascii_case("true"),
    }
    Some(true)
}
