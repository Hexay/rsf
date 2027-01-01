//! A mine dungeon's own navmesh (`ProceduralDynamicDungeon.UpdateNavMesh`), fresh and after a restart, a plain floor
//! for each cell's colliders. Needs what `livestock_live` needs.

use std::sync::Arc;

use bevy_ecs::prelude::*;
use rsf_physics::library::{ColliderLibrary, Part, PartShape};
use rsf_physics::v3;

use super::livestock_live::{FRAME, world_from};
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::math::Vec3;
use crate::npc::brain::NpcAi;
use crate::npc::navbuild::indnav::Navs;
use crate::npc::navbuild::runtime::{OwnNav, is_built};
use crate::physics::Physics;
use crate::sim::Content;
use crate::spawn_group::dungeon_cells::{DIR, DungeonCells};
use crate::truth::Prefabs;

const DUNGEON: &str = "assets/prefabs/missions/portal/minedungeon.prefab";
/// A dungeon layer's cell the map's dump has no dungeon in, and one it has.
const FREE: Vec3 = Vec3 { x: 108.0, y: 1025.0, z: 108.0 };
const DUMPED: Vec3 = Vec3 { x: -292.0, y: 1025.0, z: -892.0 };

fn floors(c: &mut Content) {
    let mut library = ColliderLibrary::default();
    for id in c.truth.pool.ids_where(|n| n.starts_with(DIR)) {
        let shape = PartShape::Box { center: v3(0.0, -0.5, 0.0), size: v3(12.0, 1.0, 12.0) };
        library.insert_prefab(id, vec![Part { layer: rsf_physics::layers::layer::WORLD, exclude_layers: 0, chain: Vec::new(), shape }]);
    }
    c.physics = Some(Physics { library: Arc::new(library), ..Physics::empty() });
}

/// The dungeon's navmesh, once built, leads from its first cell to its last.
fn walks(h: &mut super::harness::Harness, dungeon: Entity) -> usize {
    let own = h.sim.world().get::<OwnNav>(dungeon).expect("its own navmesh").0;
    for _ in 0..600 {
        if is_built(h.sim.world(), own) {
            break;
        }
        h.advance(FRAME);
    }
    let w = h.sim.world_mut();
    assert!(is_built(w, own), "built");
    let cells = &w.get::<DungeonCells>(dungeon).unwrap().0;
    let [from, to] = [cells[0].1, cells[cells.len() - 1].1].map(|p| [p.x, p.y, p.z]);
    assert!(from != to);
    let mut ai = w.resource_mut::<NpcAi>();
    let ai = &mut *ai;
    let navs = Navs::new(&mut ai.nav, &mut ai.ind);
    assert_eq!(navs.bind_at(from), Some(own), "bound to the dungeon's");
    assert!(navs.mesh(Some(own)).unwrap().calculate_path(&mut 0, from, to, true).is_some_and(|p| !p.partial));
    own
}

#[test]
fn a_mine_dungeon_has_its_own_navmesh_fresh_and_loaded() {
    let live = |c: &mut crate::ServerConfig| c.ai.npc_live = true;
    let Some(mut h) = world_from(live, floors) else { return };
    let w = h.sim.world_mut();
    let id = w.resource::<Prefabs>().id_of(DUNGEON).unwrap();
    w.insert_resource(crate::entity::invoke_handler::InvokeHandler::default());
    let before = w.resource::<NpcAi>().ind.len();
    let fresh = crate::entity::spawn::create_entity(w, id, FREE, Vec3::ZERO).unwrap();
    let dumped = crate::entity::spawn::create_entity(w, id, DUMPED, Vec3::ZERO).unwrap();
    assert!(w.get::<OwnNav>(dumped).unwrap().0 < before, "the dump's, no second one");
    assert_eq!(w.resource::<NpcAi>().ind.len(), before + 1);
    let uid = w.get::<Networkable>(fresh).unwrap().id;
    walks(&mut h, fresh);
    for _ in 0..45 {
        h.advance(FRAME);
    }
    let w = h.sim.world_mut();
    let mut npcs = w.query_filtered::<&Transform, With<crate::npc::Npc>>();
    let inside = npcs.iter(w).filter(|t| (t.position.y - FREE.y).abs() < 10.0 && (t.position.x - FREE.x).abs() < 40.0 && (t.position.z - FREE.z).abs() < 40.0).count();
    assert!(inside > 0, "a dungeon made while the server runs fills its groups");
    let save = crate::world::sav::from_bytes(&crate::persist::write::to_bytes(w).0).unwrap();
    drop(h);

    let load = |c: &mut Content| {
        floors(c);
        c.save = Some(save);
    };
    let mut h = world_from(live, load).unwrap();
    // `runtime` calls it at a server's boot
    crate::spawn_group::post_server_load(h.sim.world_mut());
    let loaded = h.sim.world().resource::<NetIndex>().0[&NetId(uid.0)];
    let own = walks(&mut h, loaded);
    crate::entity::kill::kill(h.sim.world_mut(), loaded);
    h.advance(FRAME);
    assert!(h.sim.world().resource::<NpcAi>().ind[own].region().is_none(), "gone with the dungeon");
}
