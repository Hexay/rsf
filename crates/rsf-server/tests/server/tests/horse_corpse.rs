//! A killed horse (`RidableHorse.OnDied`): its `HorseCorpse` takes the saddle bags' contents, the
//! horse's flags and breed; the saddle and bags are lost; the riders fall off.

use bevy_ecs::prelude::Entity;

use super::horse_hitch::{APPLE, Yard};
use crate::base::flags;
use crate::combat::corpse::PlayerCorpse;
use crate::combat::damage;
use crate::combat::hit::HitInfo;
use crate::entity::save::{SaveInfo, save};
use crate::entity::{NetId, NetIndex, Networkable, Transform};
use crate::loot::panel::Looting;
use crate::truth::Prefabs;
use crate::vehicle::Mounted;
use crate::vehicle::engine::Engine;
use crate::vehicle::horse_inventory::{HorseInventories, equipment_update};

const CORPSE: &str = "assets/content/vehicles/horse/horse.corpse.prefab";
const BREED: i32 = 3;

/// `n` apples in the saddle bag the horse wears.
fn load_bag(y: &mut Yard, n: i32) {
    let w = y.h.sim.world_mut();
    let bag = crate::item_create::create(w, super::horse_claim::SADDLEBAG, 1).unwrap();
    w.get_mut::<HorseInventories>(y.horse).unwrap().1.insert(bag).unwrap();
    equipment_update(w, y.horse);
    let apples = crate::item_create::create(w, APPLE, n).unwrap();
    w.get_mut::<HorseInventories>(y.horse).unwrap().0.insert(apples).expect("the bag gives slots");
}

pub(super) fn shoot(y: &mut Yard) {
    let (me, horse) = (y.me, y.horse);
    let w = y.h.sim.world_mut();
    let at = w.get::<Transform>(horse).unwrap().position.into();
    let mut hit = HitInfo::new_damage(Some(me), horse, damage::BULLET, 100_000.0, at, at);
    crate::melee::on_attacked(w, horse, &mut hit);
}

pub(super) fn corpse(y: &mut Yard) -> Option<Entity> {
    let w = y.h.sim.world_mut();
    let id = w.resource::<Prefabs>().id_of(CORPSE).unwrap();
    w.query::<(Entity, &Networkable)>().iter(w).find(|(_, n)| n.prefab_id == id).map(|(e, _)| e)
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_dead_horses_saddle_bags_are_looted_from_its_corpse() {
    let mut y = Yard::new();
    load_bag(&mut y, 7);
    let (horse, me) = (y.id(y.horse), y.me);
    y.h.sim.world_mut().get_mut::<Engine>(y.horse).unwrap().0.horse.breed = BREED;
    y.beside();
    shoot(&mut y);
    assert!(!y.h.sim.world().resource::<NetIndex>().0.contains_key(&NetId(horse)), "base.OnDied kills it at once");
    let c = corpse(&mut y).expect("a corpse");
    y.call(c, "RPC_LootCorpse", Vec::new());
    let w = y.h.sim.world();
    assert_eq!(w.get::<Looting>(me).map(|l| l.containers.len()), Some(1), "the bags' contents, not the equipment");
    let held: Vec<(i32, i32)> = w.get::<PlayerCorpse>(c).unwrap().containers[0].items.iter().map(|i| (i.itemid, i.amount)).collect();
    assert_eq!(held, [(APPLE, 7)]);
    let sent = save(w, c, SaveInfo { for_disk: false, ..SaveInfo::disk(0.0, 0) }).unwrap();
    assert_eq!(sent.lootable_corpse.unwrap().player_name.as_deref(), Some("Horse"), "HorseCorpse.lootPanelTitle");
    assert_eq!(sent.horse.map(|h| h.breed_index), Some(BREED));
}

#[test]
#[ignore = "needs out/m2-26139947 and out/truth/26139947"]
fn a_horse_shot_under_its_rider_throws_it_off_and_is_gathered() {
    let mut y = Yard::new();
    y.ride();
    let me = y.me;
    let worn = flags::get(y.h.sim.world(), y.horse);
    shoot(&mut y);
    let c = corpse(&mut y).expect("a corpse");
    let w = y.h.sim.world_mut();
    assert_eq!(flags::get(w, c) & worn, worn, "the corpse starts with the horse's flags");
    assert!(crate::entity::player_flags::is_ragdolling(w, me), "RagdollAllRiders");
    assert!(w.get::<Mounted>(me).is_some_and(|m| m.seat != c), "on its ragdoll");
    assert!(w.get::<crate::gather::dispenser::Dispenser>(c).is_some());
}
