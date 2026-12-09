//! `AntiHack.TestIsBuildingInsideSomething`: a placement whose deploy point and ray origin are
//! both inside World-layer geometry (outside every monument's bounds) is refused.

use bevy_ecs::prelude::*;
use rsf_physics::{QueryFilter, Vec3, v3};

use super::Cx;
use crate::probe::{self, Site, V};
use crate::vector::{FromProbe, Json, Vector};
use crate::world::monuments::Monuments;

/// `antihack.build_inside_check` (convars.json default): above 1, the test refuses.
const BUILD_INSIDE_CHECK: i32 = 2;
/// `antihack.mesh_inside_check_distance`.
const MESH_INSIDE_CHECK_DISTANCE: f32 = 50.0;
/// `1 << World`.
const WORLD_MASK: i32 = 65_536;

/// port: AntiHack.IsInsideMesh — the legacy path (`use_legacy_mesh_inside_check`, default true):
/// the first World hit straight up, back faces included, is a face looking up (seen from inside).
// TODO: the non-legacy RaycastNonAlloc walk (ColliderInfo.AllowBuildInsideMesh skips).
#[crate::probe::hit(vector = is_inside_mesh_vector)]
pub fn is_inside_mesh(cx: &Cx, pos: Vec3) -> bool {
    let probe = probe::call(cx.world, "AntiHack.IsInsideMesh", |_| Site { ent: None, user: None, v: vec![("pos", pos.into())] });
    let up = v3(0.0, 1.0, 0.0);
    let hit = cx.phys.world.raycast_backfaces(pos, up, MESH_INSIDE_CHECK_DISTANCE, &QueryFilter::mask(WORLD_MASK));
    probe::ret(probe, hit.is_some_and(|h| up.dot(h.normal) > 0.0))
}

/// port: AntiHack.TestIsBuildingInsideSomething — `target.ray.origin` is the only part of the
/// target it reads.
#[crate::probe::hit(vector = test_vector)]
pub fn test_is_building_inside_something(cx: &Cx, ray_origin: Vec3, deploy: Vec3) -> bool {
    let probe = probe::call(cx.world, "AntiHack.TestIsBuildingInsideSomething", |_| Site {
        ent: None,
        user: None,
        v: vec![("deployPos", deploy.into()), ("target.ray.origin", ray_origin.into())],
    });
    let in_monument = cx.world.get_resource::<Monuments>().is_some_and(|m| m.obbs.iter().any(|o| o.contains(deploy)));
    let inside = BUILD_INSIDE_CHECK > 0
        && !in_monument
        && is_inside_mesh(cx, deploy)
        && is_inside_mesh(cx, ray_origin)
        && BUILD_INSIDE_CHECK > 1;
    probe::ret(probe, inside)
}

fn vec_arg(world: &World, v: &Vector, name: &str) -> Result<Vec3, String> {
    Vec3::from_probe(&mut crate::vector::Cx::new(world, v), name)
}

fn is_inside_mesh_vector(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let pos = vec_arg(world, v, "pos")?;
    let r = is_inside_mesh(&Cx::new(world).ok_or("no physics")?, pos);
    Ok(crate::vector::ret_json(world, Some(V::Bool(r))))
}

fn test_vector(world: &mut World, v: &Vector) -> Result<Option<Json>, String> {
    let (deploy, origin) = (vec_arg(world, v, "deployPos")?, vec_arg(world, v, "target.ray.origin")?);
    let r = test_is_building_inside_something(&Cx::new(world).ok_or("no physics")?, origin, deploy);
    Ok(crate::vector::ret_json(world, Some(V::Bool(r))))
}
