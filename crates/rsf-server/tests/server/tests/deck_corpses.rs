//! A corpse and a dropped backpack on a tugboat's deck, with PhysX and in the default mode: `TriggerParent` takes them,
//! a restart keeps them there, the boat's end destroys them (`parent::contacts`).

use bevy_ecs::prelude::*;

use super::damage_fixture::player;
use super::deck_drops::Deck;
use crate::children::parent_of;
use crate::combat::corpse::PlayerCorpse;
use crate::combat::drop_container::DroppedItemContainer;
use crate::entity::Transform;

fn only<C: Component>(d: &mut Deck) -> Entity {
    let w = d.h.sim.world_mut();
    let found: Vec<Entity> = w.query_filtered::<Entity, With<C>>().iter(w).collect();
    assert_eq!(found.len(), 1, "one {}", std::any::type_name::<C>());
    found[0]
}

/// A player joins, is brought to the deck and dies there.
fn die_on_deck(d: &mut Deck, conn: u64, steam: u64, along: f32) -> Entity {
    d.h.join(conn, steam);
    let me = player(&d.h, conn);
    let from = d.w().get::<Transform>(me).unwrap().position;
    d.h.wake(conn, from);
    let mut to = d.above_deck();
    to.z += along;
    crate::entity::antihack::teleport(d.h.sim.world_mut(), me, to);
    d.run(4);
    let zero = rsf_physics::Vec3::ZERO;
    let mut hit = crate::combat::hit::HitInfo::new_damage(None, me, crate::combat::damage::GENERIC, 500.0, zero, zero);
    crate::combat::player::hurt(d.h.sim.world_mut(), me, &mut hit);
    only::<PlayerCorpse>(d)
}

/// The backpack of a first death, whose corpse is gone, and the corpse of a second one.
fn both_on_deck(d: &mut Deck) -> [Entity; 2] {
    let first = die_on_deck(d, 1, 7, 0.0);
    crate::entity::kill::kill(d.h.sim.world_mut(), first);
    let bag = only::<DroppedItemContainer>(d);
    let corpse = die_on_deck(d, 2, 8, 1.5);
    d.run(48);
    for e in [bag, corpse] {
        assert_eq!(parent_of(d.w(), e), Some(d.boat), "TriggerParent.OnEntityEnter");
        assert!(d.local(e).y > 0.0, "on the deck: {:?}", d.local(e));
    }
    d.run(16 * 10);
    [bag, corpse]
}

fn both_go_with_the_boat_and_die_with_it(physx: bool) {
    let mut d = Deck::new(physx);
    let on_deck = both_on_deck(&mut d);
    let lie = on_deck.map(|e| d.local(e));
    d.move_boat(3.0);
    d.run(4);
    for (e, l) in on_deck.into_iter().zip(lie) {
        assert_eq!(parent_of(d.w(), e), Some(d.boat));
        assert!((d.local(e) - l).length() < 0.2, "{:?} against {l:?}", d.local(e));
        assert!(d.off_its_place(e, l) < 0.4, "carried, {} m off", d.off_its_place(e, l));
    }
    let boat = d.boat;
    crate::entity::kill::kill(d.h.sim.world_mut(), boat);
    d.run(2);
    for e in on_deck {
        assert!(d.w().get::<Transform>(e).is_none(), "BaseEntity.OnParentRemoved: Kill");
    }
    let rest = only::<DroppedItemContainer>(&mut d);
    assert_eq!(parent_of(d.w(), rest), None, "the corpse's own backpack, LootableCorpse.DropItems");
}

fn both_survive_a_restart(physx: bool) {
    let mut d = Deck::new(physx);
    let on_deck = both_on_deck(&mut d);
    let lie = on_deck.map(|e| d.local(e));
    let ids = on_deck.map(|e| d.id(e));
    let mut d = d.reboot(physx);
    let on_deck = ids.map(|i| d.find(i));
    for (e, l) in on_deck.into_iter().zip(lie) {
        assert_eq!(parent_of(d.w(), e), Some(d.boat), "linked on load");
        assert!((d.local(e) - l).length() < 0.001, "{:?} against {l:?}", d.local(e));
    }
    d.run(48);
    let before = on_deck.map(|e| d.w().get::<Transform>(e).unwrap().position);
    d.move_boat(3.0);
    d.run(4);
    for ((e, l), was) in on_deck.into_iter().zip(lie).zip(before) {
        assert_eq!(parent_of(d.w(), e), Some(d.boat));
        // a loaded corpse is launched again (SetupRigidBody) and may roll
        assert!((d.local(e) - l).length() < 2.0, "{:?} against {l:?}", d.local(e));
        let now = d.w().get::<Transform>(e).unwrap().position;
        assert!((now.x - was.x - 3.0).abs() < 0.5, "carried: {now:?} from {was:?}");
    }
}

macro_rules! both_modes {
    ($($story:ident: $default:ident, $physx:ident;)*) => {$(
        #[test]
        #[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
        fn $default() {
            $story(false);
        }

        #[cfg(feature = "physx")]
        #[test]
        #[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
        fn $physx() {
            $story(true);
        }
    )*};
}

both_modes! {
    both_go_with_the_boat_and_die_with_it: a_corpse_and_a_backpack_go_with_the_boat_by_default, a_corpse_and_a_backpack_go_with_the_boat_in_physx;
    both_survive_a_restart: a_corpse_and_a_backpack_on_deck_survive_a_restart_by_default, a_corpse_and_a_backpack_on_deck_survive_a_restart_in_physx;
}
