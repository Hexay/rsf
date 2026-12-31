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
    if physx {
        // a PhysX boat's body puts its Transform back: `both_are_driven_along`
        return;
    }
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

/// Fuelled, started and driven 8 s by a player's messages, after a restart or not: both keep their place on the deck.
#[cfg(feature = "physx")]
fn both_are_driven_along(restart: bool) {
    use rsf_vehicle::input::button::{FORWARD, LEFT};
    let mut d = Deck::new(true);
    let mut on_deck = both_on_deck(&mut d);
    if restart {
        let ids = on_deck.map(|e| d.id(e));
        d = d.reboot(true);
        on_deck = ids.map(|i| d.find(i));
    }
    d.run(48);
    let boat = d.boat;
    let mut s = d.sail();
    s.mount();
    s.refuel(100);
    s.call("RPC_EngineToggle", vec![1]);
    assert!(s.on(), "engine off");
    let lies = |s: &super::boat_afloat::Skipper, e| crate::children::parenting::local_pose_of(s.h.sim.world(), e).map(|p| p.0);
    let pos = |s: &super::boat_afloat::Skipper, e| rsf_physics::Vec3::from(s.h.sim.world().get::<Transform>(e).unwrap().position);
    let (before, from, was) = (on_deck.map(|e| lies(&s, e).expect("on the deck")), pos(&s, boat), on_deck.map(|e| pos(&s, e)));
    s.hold(FORWARD, 96);
    s.hold(FORWARD | LEFT, 32);
    let went = (pos(&s, boat) - from).length();
    for ((e, l), was) in on_deck.into_iter().zip(before).zip(was) {
        let (now, moved) = (lies(&s, e), (pos(&s, e) - was).length());
        let place = now.map(|now| (pos(&s, e) - crate::parent::to_world(s.h.sim.world(), boat, now)).length());
        println!("measured restart {restart}: boat {went} m, it {moved} m, lay at {l:?}, now {now:?}, {place:?} m off its place");
        assert!(went > 10.0, "the boat went {went} m");
        assert_eq!(parent_of(s.h.sim.world(), e), Some(boat));
        assert!((now.unwrap() - l).length() < 0.5 && place.unwrap() < 0.05);
    }
}

#[cfg(feature = "physx")]
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_corpse_and_a_backpack_are_driven_along() {
    both_are_driven_along(false);
}

#[cfg(feature = "physx")]
#[test]
#[ignore = "needs out/m2-26139947, out/truth/26139947 and out/physics/26139947"]
fn a_corpse_and_a_backpack_are_driven_along_after_a_restart() {
    both_are_driven_along(true);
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
