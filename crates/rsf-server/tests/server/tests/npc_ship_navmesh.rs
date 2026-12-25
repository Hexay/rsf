//! A saved ghost ship's own navmesh after a restart (`IndependantNavmesh.OnEnable`): the install's ship and
//! scientists, a plain deck for its colliders. Needs what `livestock_live` needs.

use std::sync::Arc;

use rsf_ai::agent::Agent;
use rsf_ai::agent::tick::Frame;
use rsf_physics::library::{ColliderLibrary, Part, PartShape};
use rsf_physics::v3;

use super::livestock_live::world_from;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::math::Vec3;
use crate::npc::brain::NpcAi;
use crate::npc::navbuild::indnav::Navs;
use crate::npc::navbuild::runtime::OwnNav;
use crate::physics::Physics;
use crate::sim::Content;

const SHIP: &str = "assets/prefabs/misc/ghostships/ghostship.prefab";
/// Off bigmap's shore.
const AT: Vec3 = Vec3 { x: 940.0, y: 0.0, z: 940.0 };
const DECK: f32 = 4.0;

/// The ship's collider: a deck 30 m long, its top at `DECK`.
fn deck(c: &mut Content) {
    let mut library = ColliderLibrary::default();
    let shape = PartShape::Box { center: v3(0.0, DECK - 0.5, 0.0), size: v3(30.0, 1.0, 10.0) };
    let id = c.truth.prefabs.id_of(SHIP).unwrap();
    library.insert_prefab(id, vec![Part { layer: rsf_physics::layers::layer::WORLD, exclude_layers: 0, chain: Vec::new(), shape }]);
    c.physics = Some(Physics { library: Arc::new(library), ..Physics::empty() });
}

#[test]
fn a_scientist_walks_the_deck_of_a_loaded_ghost_ship() {
    let live = |c: &mut crate::ServerConfig| c.ai.npc_live = true;
    let Some(mut h) = world_from(live, deck) else { return };
    let w = h.sim.world_mut();
    let id = w.resource::<crate::truth::Prefabs>().id_of(SHIP).unwrap();
    let fresh = crate::entity::spawn::create_entity(w, id, AT, Vec3::ZERO).unwrap();
    assert!(w.get::<OwnNav>(fresh).is_some(), "a fresh ship's");
    let uid = w.get::<Networkable>(fresh).unwrap().id;
    let save = crate::world::sav::from_bytes(&crate::persist::write::to_bytes(w).0).unwrap();
    drop(h);

    let load = |c: &mut Content| {
        deck(c);
        c.save = Some(save);
    };
    let mut h = world_from(live, load).unwrap();
    let w = h.sim.world_mut();
    let ship = w.resource::<NetIndex>().0[&NetId(uid.0)];
    let own = w.get::<OwnNav>(ship).expect("the loaded ship's").0;
    let mut ai = w.resource_mut::<NpcAi>();
    let ai = &mut *ai;
    let class = ai.data.classes.iter().filter(|(_, c)| c.prefab.agent.is_some()).min_by_key(|(id, _)| **id).unwrap().1.clone();
    let navs = Navs::new(&mut ai.nav, &mut ai.ind);
    let (from, to) = ([AT.x - 12.0, DECK, AT.z], [AT.x + 12.0, DECK, AT.z + 3.0]);
    let bound = navs.bind_at(from);
    assert_eq!(bound, Some(own), "bound to the ship's");
    let nav = navs.mesh(bound).unwrap();
    assert!(nav.calculate_path(&mut 0, from, to, true).is_some_and(|p| !p.partial));
    let mut agent = Agent::new_in(nav, class.prefab.agent.clone().unwrap(), from, [0.0, 0.0, 0.0, 1.0], navs.space(bound));
    assert!(agent.set_destination(nav, to, 0.0));
    let dt = 1.0 / 30.0;
    for i in 0..1800 {
        agent.tick(nav, Frame { dt, smooth_dt: dt, time: i as f32 * dt });
    }
    let off = (agent.position[0] - to[0]).hypot(agent.position[2] - to[2]);
    assert!(off < 1.0, "{off} m short, at {:?}", agent.position);
}
