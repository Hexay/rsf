//! A sprinkler's splash targets, rsf-io's `Env::splash_candidates` / `wants_splash` / `do_splash`:
//! `Sprinkler.SplashableGrid` (32 m cells; entities in it at their position, in cell order, net id
//! within a cell for vanilla's HashSet order), the moved `DynamicObjectsTrigger`'s OBB and
//! `CanEverSplashEntity`. Members: planters and `splash_targets`. TODO: torches, pools, beehives,
//! the trigger's own contents (players walking in), a tilted sprinkler's trigger bounds.

use bevy_ecs::prelude::*;
use crate::math::cast::MonoClamp;
use rsf_io::env::Splashable;
use rsf_physics::vanilla::{Bounds, Obb};
use rsf_physics::{Vec3, v3};

use super::splash_targets::{self, Registered};
use crate::entity::Networkable;

const CELL: f32 = 32.0;
const GRID_WORLD: f32 = 8096.0;
/// `DynamicSplashTrigger`'s capsule (r 3, height 1, Y axis) world `bounds.extents` upright, as the
/// io-kinetic vectors record it after the move.
const TRIGGER_EXTENTS: Vec3 = v3(3.0, f32::from_bits(0x4040_0014), 3.0);
const PLANTER: &str = "PlanterBox";

fn convar(world: &World, name: &str, default: f32) -> f32 {
    let vars = world.get_resource::<crate::conn::convars::ConsoleVars>();
    vars.and_then(|v| v.get(name)).and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// `Spatial.Grid.Clamp((v + CenterX ± radius) / CellSize)`, the quotient rounded once (Mono).
fn cell(v: f64) -> i32 {
    let n = (GRID_WORLD / CELL + 0.5) as i32; // as-ok: constants
    crate::math::cast::f32_i32((v / CELL as f64) as f32).mono_clamp(0, n - 1)
}

/// port: Sprinkler.DoSplash's cache refresh up to `IsVisible` — the trigger moved between the
/// eyes' points `sprinklerRadius / 2` and `sprinklerEyeHeightOffset` (scaled by tilt) up, the grid
/// queried `sprinklerRadius` around it, each entity kept when its `WorldSpaceBounds` meets the
/// trigger's OBB.
#[crate::probe::hit]
pub fn candidates(world: &World, eyes: [f32; 3], up: [f32; 3]) -> Vec<Splashable> {
    use crate::math::unity::{angle_v, native::from_to_rotation_q, normalized_v};
    let radius = convar(world, "server.sprinklerradius", 3.0);
    let (eyes, up) = (v3(eyes[0], eyes[1], eyes[2]), v3(up[0], up[1], up[2]));
    let tilt = crate::math::mathf::clamp(angle_v(up, v3(0.0, 1.0, 0.0)) / 180.0, 0.2, 1.0);
    let offset = convar(world, "server.sprinklereyeheightoffset", 3.0) * tilt;
    let a = eyes + up * (radius * 0.5);
    let b = eyes + up * offset;
    let l = |a: f32, b: f32| (a as f64 + (b as f64 - a as f64) * 0.5) as f32;
    let mid = v3(l(a.x, b.x), l(a.y, b.y), l(a.z, b.z));
    let rot = from_to_rotation_q(v3(0.0, 1.0, 0.0), normalized_v(mid - a));
    let obb = Obb::new(mid, v3(1.0, 1.0, 1.0), rot, Bounds::from_size(Vec3::ZERO, TRIGGER_EXTENTS * 2.0));
    let half = GRID_WORLD as f64 * 0.5;
    let (x0, x1) = (cell(mid.x as f64 + half - radius as f64), cell(mid.x as f64 + half + radius as f64));
    let (z0, z1) = (cell(mid.z as f64 + half - radius as f64), cell(mid.z as f64 + half + radius as f64));
    let planters = world.get_resource::<crate::farming::Farming>().map(|f| &f.0.planters);
    let Some(mut q) = world.try_query::<(Entity, &Networkable, Has<Registered>)>() else { return Vec::new() };
    let mut found: Vec<(i32, i32, u64, Entity, &'static str)> = q
        .iter(world)
        .filter_map(|(e, n, reg)| {
            let class = if planters.is_some_and(|p| p.contains_key(&n.id.0)) {
                PLANTER
            } else if reg {
                splash_targets::class_of(world, e)?
            } else {
                return None;
            };
            let p = crate::entity::bounds::world_frame(world, e).0;
            let (cx, cz) = (cell(p.x as f64 + half), cell(p.z as f64 + half));
            ((x0..=x1).contains(&cx) && (z0..=z1).contains(&cz)).then_some((cx, cz, n.id.0, e, class))
        })
        .collect();
    found.sort_unstable_by_key(|k| (k.0, k.1, k.2));
    found
        .into_iter()
        .filter(|&(.., e, _)| crate::entity::bounds::world_bounds(world, e).is_some_and(|wb| obb.intersects(&wb)))
        .map(|(_, _, id, _, class)| Splashable { id, class })
        .collect()
}

fn entity(world: &World, id: u64) -> Option<Entity> {
    crate::farming::entity_of(world, id)
}

pub fn wants(world: &World, t: Splashable, liquid: &str, amount: i32) -> bool {
    if t.class == PLANTER {
        return crate::liquid::splash::planter_wants(world, t.id, liquid);
    }
    entity(world, t.id).is_some_and(|e| splash_targets::wants(world, e, t.class, amount))
}

pub fn splash(world: &mut World, t: Splashable, liquid: &str, amount: i32) -> i32 {
    if t.class == PLANTER {
        return crate::liquid::splash::planter_splash(world, t.id, liquid, amount);
    }
    entity(world, t.id).map_or(0, |e| splash_targets::splash(world, e, t.class, amount))
}
