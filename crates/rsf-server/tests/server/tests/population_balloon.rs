//! A balloon that its population makes on the running server sends its moves, as one from the console does.

use bevy_ecs::prelude::{Entity, World};

use crate::entity::Networkable;
use crate::entity::invoke_handler::InvokeHandler;

const BALLOON: &str = "assets/prefabs/deployable/hot air balloon/hotairballoon.prefab";
/// A fill draws how many it makes.
const FILLS: usize = 20;

fn balloons(w: &mut World) -> Vec<Entity> {
    let id = w.resource::<crate::truth::Prefabs>().id_of(BALLOON).expect(BALLOON);
    w.query::<(Entity, &Networkable)>().iter(w).filter(|(_, n)| n.prefab_id == id).map(|(e, _)| e).collect()
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_balloon_of_its_population_sends_its_moves() {
    let mut sim = super::player_water::boot_with(|c| c.determ.start_follows = true);
    let w = sim.world_mut();
    crate::determinism::start::install_free(w);
    for e in balloons(w) {
        crate::entity::kill::kill(w, e);
    }
    // one per km2, and this map has just that: the filter leaves room for none
    let id = w.resource::<crate::truth::Prefabs>().id_of(BALLOON).unwrap();
    for p in &mut w.resource_mut::<crate::populate::Spawner>().handler.populations {
        if p.prefabs.iter().any(|x| x.id == id) {
            p.def.target_density = 30.0;
        }
    }
    let fill = crate::console::Arg::parse(crate::console::Source::Server, "spawn.fill_populations").unwrap();
    let fills = (1..=FILLS).find(|_| {
        crate::populate::fill_populations_command(w, &fill);
        !balloons(w).is_empty()
    });
    let made = balloons(w);
    println!("measured balloons: {} after {fills:?} fills", made.len());
    assert!(!made.is_empty(), "no balloon in {FILLS} fills");
    for e in made {
        let methods: Vec<_> = w.resource::<InvokeHandler>().queued().iter().filter(|a| a.key.sender.entity() == Some(e)).map(|a| a.key.method).collect();
        assert_eq!(methods.first(), Some(&"BaseEntity.NetworkPositionTick"), "{methods:?}");
    }
}
