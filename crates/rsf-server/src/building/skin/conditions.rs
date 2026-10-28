//! The `ModelConditionTest`s a skin's conditional models run against the block: socket links to
//! neighbouring blocks (`BaseEntity.FindLink`), their grade and facing, outside checks, variants.

use bevy_ecs::prelude::*;
use rsf_physics::{Vec3, v3};

use super::defs::{Cond, Model, Shape};
use crate::building::Block;
use crate::building::geom::angle;
use crate::entity::Networkable;
use crate::entity::bounds::rotation_of;
use crate::stability::Links;
use crate::stability::links::entity_links;
use crate::truth::Prefabs;

const WALL_SOCKETS_LEFT: [&str; 5] = [
    "wall/sockets/stability/2",
    "wall.half/sockets/stability/2",
    "wall.low/sockets/stability/2",
    "wall.doorway/sockets/stability/2",
    "wall.window/sockets/stability/2",
];
const WALL_SOCKETS_RIGHT: [&str; 5] = [
    "wall/sockets/stability/1",
    "wall.half/sockets/stability/1",
    "wall.low/sockets/stability/1",
    "wall.doorway/sockets/stability/1",
    "wall.window/sockets/stability/1",
];

/// One neighbour on a link: the other block and the name of its socket.
struct Conn {
    other: Entity,
    name: String,
}

/// The block's links after `GetEntityLinks()` (which links to its neighbours first).
struct View<'w> {
    world: &'w World,
    e: Entity,
    links: Option<Links>,
}

impl View<'_> {
    /// port: BaseEntity.FindLink(string[]) — the first link, in socket order, named in `names`.
    fn find(&self, names: &[&str]) -> Option<Vec<Conn>> {
        let l = self.links.as_ref()?;
        let i = l.def.sockets.iter().position(|s| names.contains(&s.name.as_str()))?;
        Some(
            l.links[i]
                .connections
                .iter()
                .map(|&(other, j)| Conn {
                    other,
                    name: self
                        .world
                        .get::<Links>(other)
                        .and_then(|o| o.def.sockets.get(j).map(|s| s.name.clone()))
                        .unwrap_or_default(),
                })
                .collect(),
        )
    }

    fn occupied(&self, name: &str) -> bool {
        self.find(&[name]).is_some_and(|c| !c.is_empty())
    }

    fn grade(&self, e: Entity) -> Option<i32> {
        self.world.get::<Block>(e).map(|b| b.grade)
    }

    fn forward(&self, e: Entity) -> Vec3 {
        rotation_of(self.world, e).rotate(v3(0.0, 0.0, 1.0))
    }

    /// `blockDefinition.info.name.token`: the prefab file name with `.` as `_` for every block
    /// these tests name (roof, roof_triangle, foundation, foundation_triangle, foundation_steps).
    fn token(&self, e: Entity) -> String {
        let path = self
            .world
            .get::<Networkable>(e)
            .and_then(|n| self.world.resource::<Prefabs>().get(n.prefab_id))
            .map(|p| p.path.to_ascii_lowercase())
            .unwrap_or_default();
        let file = path.rsplit('/').next().unwrap_or_default();
        file.strip_suffix(".prefab").unwrap_or(file).replace('.', "_")
    }
}

/// port: Vector3.SignedAngle (Mathf.Sign(0) is 1).
fn signed_angle(from: Vec3, to: Vec3, axis: Vec3) -> f32 {
    let c = v3(from.y * to.z - from.z * to.y, from.z * to.x - from.x * to.z, from.x * to.y - from.y * to.x);
    let s = axis.x * c.x + axis.y * c.y + axis.z * c.z;
    angle(from, to) * if s < 0.0 { -1.0 } else { 1.0 }
}

/// port: ConditionalModel.RunTests — every condition passes.
pub fn run_tests(world: &mut World, e: Entity, models: &[Model], i: usize) -> bool {
    entity_links(world, e, true);
    let view = View { world, e, links: world.get::<Links>(e).cloned() };
    models[i].conditions.iter().all(|c| test(&view, models, c))
}

fn test(v: &View, models: &[Model], c: &Cond) -> bool {
    match c {
        Cond::Wall => !wall_triangle(v, true) && !wall_triangle(v, false),
        Cond::WallTriangleLeft => wall_triangle(v, true),
        Cond::WallTriangleRight => wall_triangle(v, false),
        Cond::WallCornerLeft => wall_corner(v, true),
        Cond::WallCornerRight => wall_corner(v, false),
        Cond::FoundationSide(s) => foundation_side(v, s),
        Cond::FoundationCornerLeft(s) | Cond::FoundationCornerRight(s) => foundation_corner(v, s),
        Cond::RoofTop => roof_edge(v, "5", "6", "3", "4"),
        Cond::RoofBottom => roof_edge(v, "3", "4", "5", "6"),
        Cond::RoofTriangle => v.find(&["roof/sockets/wall-female"]).is_none_or(|c| c.is_empty()),
        Cond::RoofLeft { angle, shape } => roof_side(v, *angle, *shape, true),
        Cond::RoofRight { angle, shape } => roof_side(v, *angle, *shape, false),
        Cond::RampHigh => v.find(&["ramp/sockets/block-male/1"]).is_some_and(|c| c.is_empty()),
        Cond::RampLow => v.find(&["ramp/sockets/block-male/1"]).is_some_and(|c| !c.is_empty()),
        Cond::SpiralStairs => spiral_stairs(v),
        Cond::Outside => outside(v),
        Cond::Inside => !outside(v),
        // Wallpaper is not modelled: no block has any (`HasWallpaper` false).
        Cond::Wallpaper { wants, .. } => !wants,
        Cond::Variant { seed, index, count } => variant(v, *seed, *index, *count),
        Cond::Ref { model, negate } => {
            models[*model].conditions.iter().all(|c| test(v, models, c)) != *negate
        }
        Cond::Unknown(_) => false,
    }
}

/// port: ModelConditionTest_WallTriangleLeft/Right.CheckCondition — no wall, floor or the
/// side's stability neighbour, and a roof (within 10°) or roof triangle (40°) on the top socket.
fn wall_triangle(v: &View, left: bool) -> bool {
    let stability = if left { "wall/sockets/stability/1" } else { "wall/sockets/stability/2" };
    let blocked = ["wall/sockets/wall-female", "wall/sockets/floor-female/1", "wall/sockets/floor-female/2",
        "wall/sockets/floor-female/3", "wall/sockets/floor-female/4", stability];
    if blocked.iter().any(|s| v.occupied(s)) {
        return false;
    }
    let Some(conns) = v.find(&["wall/sockets/neighbour/1"]) else {
        return false;
    };
    let fwd = v.forward(v.e);
    conns.iter().any(|c| {
        if v.grade(c.other).is_none() {
            return false;
        }
        let other = v.forward(c.other);
        let other = if left { other } else { -other };
        match v.token(c.other).as_str() {
            "roof" => angle(fwd, other) < 10.0,
            "roof_triangle" => angle(fwd, other) < 40.0,
            _ => false,
        }
    })
}

/// port: ModelConditionTest_WallCornerLeft/Right.DoTest
fn wall_corner(v: &View, left: bool) -> bool {
    let (sockets, own) = if left { (&WALL_SOCKETS_LEFT, "sockets/stability/2") } else { (&WALL_SOCKETS_RIGHT, "sockets/stability/1") };
    let (Some(conns), Some(grade)) = (v.find(sockets), v.grade(v.e)) else {
        return false;
    };
    let mut result = false;
    for c in &conns {
        let Some(other_grade) = v.grade(c.other) else { continue };
        let num = signed_angle(v.forward(v.e), v.forward(c.other), v3(0.0, 1.0, 0.0));
        if c.name.ends_with(own) {
            let bad = if left { num > -10.0 || num < -100.0 } else { num < 10.0 || num > 100.0 };
            if bad {
                return false;
            }
            continue;
        }
        if num < 10.0 && num > -10.0 {
            return false;
        }
        if (left && num < -10.0) || (!left && num > 10.0) {
            return false;
        }
        if other_grade == grade {
            result = true;
        }
    }
    result
}

/// port: ModelConditionTest_FoundationSide.DoTest — no stone, metal or armoured block (other
/// than steps) on the side's socket.
fn foundation_side(v: &View, socket: &str) -> bool {
    let Some(conns) = v.find(&[socket]) else {
        return false;
    };
    !conns.iter().any(|c| {
        v.token(c.other) != "foundation_steps" && v.grade(c.other).is_some_and(|g| (2..=4).contains(&g))
    })
}

/// port: ModelConditionTest_FoundationCornerLeft/Right.DoTest — no foundation (square or
/// triangle) on the corner socket.
fn foundation_corner(v: &View, socket: &str) -> bool {
    let Some(conns) = v.find(&[socket]) else {
        return false;
    };
    !conns.iter().any(|c| {
        v.grade(c.other).is_some() && matches!(v.token(c.other).as_str(), "foundation" | "foundation_triangle")
    })
}

/// port: ModelConditionTest_RoofTop / RoofBottom — false only when both of this edge's
/// neighbour sockets meet the opposite edge's (`a`↔`c`, `b`↔`d`).
fn roof_edge(v: &View, a: &str, b: &str, c: &str, d: &str) -> bool {
    let meets = |mine: &str, theirs: &str| -> Option<bool> {
        let names = [format!("roof/sockets/neighbour/{mine}"), format!("roof.triangle/sockets/neighbour/{mine}")];
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let conns = v.find(&names)?;
        Some(conns.iter().any(|x| x.name.ends_with(&format!("sockets/neighbour/{theirs}"))))
    };
    let (Some(first), Some(second)) = (meets(a, c), meets(b, d)) else {
        return false;
    };
    !(first && second)
}

/// port: ModelConditionTest_RoofLeft/Right.DoTest
fn roof_side(v: &View, angle_type: i32, shape: Shape, left: bool) -> bool {
    let (mine, theirs) = if left { ("4", "3") } else { ("3", "4") };
    let Some(grade) = v.grade(v.e) else {
        return false;
    };
    let names = [format!("roof/sockets/neighbour/{mine}"), format!("roof.triangle/sockets/neighbour/{mine}")];
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let Some(conns) = v.find(&names) else {
        return false;
    };
    let end = format!("sockets/neighbour/{theirs}");
    if angle_type == -1 {
        return !conns.iter().any(|c| c.name.ends_with(&end));
    }
    if conns.is_empty() {
        return false;
    }
    let convex = angle_type > 10;
    let mut result = false;
    for c in &conns {
        let shape_ok = match shape {
            Shape::Any => true,
            Shape::Square => c.name.starts_with("roof/"),
            Shape::Triangle => c.name.starts_with("roof.triangle/"),
        };
        if !c.name.ends_with(&end) || !shape_ok || v.grade(c.other) != Some(grade) {
            continue;
        }
        let a = signed_angle(v.forward(v.e), v.forward(c.other), v3(0.0, 1.0, 0.0));
        let a = if left { a } else { -a };
        let n = angle_type as f32;
        if a < n - 10.0 || a > n + 10.0 {
            if convex {
                return false;
            }
        } else {
            result = true;
        }
    }
    result
}

/// port: ModelConditionTest_SpiralStairs.DoTest
fn spiral_stairs(v: &View) -> bool {
    let Some(grade) = v.grade(v.e) else {
        return false;
    };
    let Some(stairs) = v.find(&["block.stair.spiral/sockets/stairs-female/1", "block.stair.spiral.triangle/sockets/stairs-female/1"]) else {
        return false;
    };
    if stairs.iter().any(|c| v.grade(c.other) == Some(grade)) {
        return false;
    }
    v.find(&["block.stair.spiral/sockets/floor-female/1", "block.stair.spiral.triangle/sockets/floor-female/1"])
        .is_none_or(|c| c.is_empty())
}

/// port: ModelConditionTest_Outside.CheckCondition — `IsOutside` at the top of the world bounds.
fn outside(v: &View) -> bool {
    let Some(top) = crate::entity::bounds::world_bounds(v.world, v.e).map(|o| o.get_point(0.0, 1.0, 0.0)) else {
        return true;
    };
    crate::privilege::outside::is_outside_at_point(v.world, v.e, top)
}

/// port: ModelConditionTest_Variant.DoTest — `SeedRandom.Wanghash` three times over net id + seed.
fn variant(v: &View, seed: u64, index: u64, count: u64) -> bool {
    let mut x = v.world.get::<Networkable>(v.e).map_or(0, |n| n.id.0).wrapping_add(seed);
    for _ in 0..3 {
        x ^= x >> 30;
        x = x.wrapping_mul(13_787_848_793_156_543_929);
        x ^= x >> 27;
        x = x.wrapping_mul(10_723_151_780_598_845_931);
        x ^= x >> 31;
    }
    count != 0 && x % count == index
}
