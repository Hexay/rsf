//! The independent navmeshes of a map nobody dumped: the monuments out at sea (`MonumentNavMesh`, the oil rigs) at their
//! records and each underwater lab's round its colliders. Sizes are prefab data: any map's dump has them ([`ANY`]).

use std::collections::HashMap;

use bevy_ecs::prelude::*;
use rsf_nav::build::params::{Bounds, Payload};
use rsf_physics::library::{ColliderLibrary, Part, Trs};
use rsf_physics::rigid::bounds::{Geom as Px, world_bounds};
use rsf_physics::{Geom, Quat, Vec3, v3};
use rsf_proto::generated::protobuf::PrefabData;

use super::indnav::{File, IndNav, IndNavs};
use crate::npc::brain::world_zones;
use crate::truth::monument_zones::MonumentZones;
use crate::truth::{Prefabs, StringPool};

pub const ANY: &str = "indnav.json";
/// NavMeshTools.EncapsulateNavmeshColliders leaves out Prevent_Building.
const PREVENT_BUILDING: u8 = 29;

/// The navmeshes of the map records `map`: the monuments', then the labs'.
pub fn of_map(map: &[PrefabData], lib: &ColliderLibrary, pool: &StringPool, monuments: &MonumentZones, any: &File, payload: &Payload) -> Vec<IndNav> {
    let sizes: HashMap<&str, [f32; 3]> = any.monuments().collect();
    let mut out = Vec::new();
    for p in map {
        let path = pool.name(p.id);
        let Some(&size) = sizes.get(path) else { continue };
        let at = world_zones::root(p);
        if !payload.bounds.contains([at.position.x, at.position.y, at.position.z]) {
            let r = at.rotation;
            out.push(IndNav::new(path.to_owned(), at.position, [r.x, r.y, r.z, r.w], size, false, false, payload));
        }
    }
    for lab in world_zones::labs(map, monuments) {
        match structure_bounds(map, lib, &lab) {
            Some(b) => out.push(IndNav::new("underwater lab".into(), v3(b.center[0], b.center[1], b.center[2]), [0.0, 0.0, 0.0, 1.0], b.size(), false, true, payload)),
            None => tracing::warn!("an underwater lab has no bakeable colliders, it will have no navmesh at all"),
        }
    }
    out
}

/// port: GenerateDungeonBase.TryGetStructureBounds
/// `lab`: its entrance and links as [`world_zones::labs`] gives them.
#[crate::probe::hit]
fn structure_bounds(map: &[PrefabData], lib: &ColliderLibrary, lab: &[(usize, Vec<Vec3>)]) -> Option<Bounds> {
    let mut all: Option<Bounds> = None;
    for (record, node) in lab {
        let at = world_zones::root(&map[*record]);
        let root = Trs { position: at.position, rotation: at.rotation, scale: at.scale };
        let parts = lib.prefab(map[*record].id).unwrap_or_default().iter().filter(|q| q.layer != PREVENT_BUILDING && below(q, node));
        for b in parts.filter_map(|q| lib.place_part(q, &root, None)).filter_map(|g| collider_bounds(&g)) {
            match &mut all {
                // Unity's Encapsulate(Bounds) takes the two corners one after the other, rounding twice
                Some(a) => [b.min(), b.max()].into_iter().for_each(|center| a.encapsulate(&Bounds { center, extents: [0.0; 3] })),
                None => all = Some(b),
            }
        }
    }
    all
}

/// Whether `part` hangs under the node at `path` (the local positions from the root's child down to it).
fn below(part: &Part, path: &[Vec3]) -> bool {
    let bits = |v: Vec3| [v.x, v.y, v.z].map(f32::to_bits);
    part.chain.len() >= path.len() && part.chain.iter().zip(path).all(|(t, &p)| bits(t.position) == bits(p))
}

/// `Collider.bounds`: PhysX's world bounds of the placed shape.
fn collider_bounds(g: &Geom) -> Option<Bounds> {
    let (geom, q, p) = match g {
        Geom::Box(o) => (Px::Box { half: o.half }, o.rotation, o.center),
        Geom::Sphere { center, radius } => (Px::Sphere { radius: *radius }, Quat::IDENTITY, *center),
        Geom::Capsule { a, b, radius, physx } => {
            let (center, half) = physx.map_or(((*a + *b) * 0.5, (*a - *b) * 0.5), |s| (s.center, s.half));
            let reach = v3(half.x.abs() + radius, half.y.abs() + radius, half.z.abs() + radius);
            return Some(of_min_max(center - reach, center + reach));
        }
        Geom::Mesh { mesh, position, rotation, scale, .. } => {
            let b = mesh.local_bounds();
            let (center, extents) = ((b.min + b.max) * 0.5, (b.max - b.min) * 0.5);
            (Px::Convex { center, extents, vertices: Vec::new(), tight: false, scale: *scale, scale_rot: Quat::IDENTITY, mass: Default::default() }, *rotation, *position)
        }
    };
    world_bounds(&geom, q, p, 1.0).map(|(lo, hi)| of_min_max(lo, hi))
}

fn of_min_max(lo: Vec3, hi: Vec3) -> Bounds {
    let (c, e) = ((lo + hi) * 0.5, (hi - lo) * 0.5);
    Bounds { center: [c.x, c.y, c.z], extents: [e.x, e.y, e.z] }
}

/// The world's; none without its records, colliders or [`ANY`].
/// TODO(exact): the loaded mine dungeons' (`ProceduralDynamicDungeon.UpdateNavMesh`).
pub(super) fn of_world(world: &World, payload: &Payload) -> IndNavs {
    let parts = || {
        let any = File::read(&world.resource::<crate::config::ServerConfig>().truth.join(ANY))?;
        let (map, physics) = (world.get_resource::<crate::world::WorldInfo>()?, world.get_resource::<crate::physics::Physics>()?);
        let (pool, prefabs) = (world.get_resource::<StringPool>()?, world.get_resource::<Prefabs>()?);
        let navs = of_map(&map.prefabs, &physics.library, pool, &prefabs.monument_zones, &any, payload);
        Some(IndNavs(navs, any.prefabs()))
    };
    parts().unwrap_or_default()
}
