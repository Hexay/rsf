//! After a death: the corpse's removal drops what it holds into a backpack with the dead
//! player's name (`LootableCorpse.DropItems`), and a user that died and left rejoins a new player
//! that waits dead for `respawn` (`UserPersistence` + `ServerMgr.SpawnNewPlayer`).

use std::time::Duration;

use rsf_net::Payload;

use super::damage_fixture::{BACKPACK, Fight, player};
use crate::combat::corpse::PlayerCorpse;
use crate::combat::drop_container::{DroppedItemContainer, removal_time};
use crate::entity::Networkable;
use crate::entity::player::{Player, life};
use crate::loot::LootInventory;

pub(super) fn kill_b(f: &mut Fight) {
    let b = f.b();
    let w = f.h.sim.world_mut();
    let mut hit = crate::combat::hit::HitInfo::new_damage(
        None,
        b,
        crate::combat::damage::GENERIC,
        500.0,
        rsf_physics::Vec3::ZERO,
        rsf_physics::Vec3::ZERO,
    );
    crate::combat::player::hurt(w, b, &mut hit);
    assert_eq!(w.get::<Player>(b).unwrap().lifestate, life::DEAD);
}

/// LootableCorpse.TakeFrom moves the used-up item along; BasePlayer's Strip then runs DoRemoves.
#[test]
fn a_dead_players_used_up_item_leaves_the_corpse_with_the_strip() {
    let mut f = Fight::new();
    let b = f.b();
    let w = f.h.sim.world_mut();
    let belt = crate::item::moves::BELT;
    let used = w.get::<crate::entity::inventory::PlayerInventory>(b).unwrap().containers.0[belt].items[0].clone();
    let main = crate::item::moves::MAIN;
    let kept = crate::item::Item { uid: used.uid + 1000, held_entity: 0, position: 3, ..used.clone() };
    let spent = crate::item::Item { uid: used.uid + 1001, held_entity: 0, position: 4, ..used };
    let (kept_uid, spent_uid) = (kept.uid, spent.uid);
    let mut inv = w.get_mut::<crate::entity::inventory::PlayerInventory>(b).unwrap();
    inv.containers.0[main].items.extend([kept, spent]);
    crate::item::removes::remove_player_item(w, b, spent_uid);
    assert_eq!(w.resource::<crate::item::removes::ItemRemoves>().0.len(), 1);

    kill_b(&mut f);
    let w = f.h.sim.world_mut();
    assert!(w.resource::<crate::item::removes::ItemRemoves>().0.is_empty());
    let corpse = w.query::<&PlayerCorpse>().iter(w).next().expect("a corpse");
    let uids: Vec<u64> = corpse.containers.iter().flat_map(|c| &c.items).map(|i| i.uid).collect();
    assert!(uids.contains(&kept_uid), "{uids:?}");
    assert!(!uids.contains(&spent_uid), "{uids:?}");
}

#[test]
fn a_removed_corpse_drops_its_items_into_the_dead_players_backpack() {
    let mut f = Fight::new();
    kill_b(&mut f);
    let w = f.h.sim.world_mut();
    let (corpse, held) = {
        let mut q = w.query::<(bevy_ecs::entity::Entity, &PlayerCorpse)>();
        let (e, c) = q.iter(w).next().expect("a corpse");
        (e, c.containers.iter().map(|c| c.items.len()).sum::<usize>())
    };
    assert!(held > 0);
    crate::entity::kill::kill(w, corpse);
    let mut q = w.query::<(bevy_ecs::entity::Entity, &Networkable, &DroppedItemContainer, &LootInventory)>();
    let (bag, net, owner, inv) = q.iter(w).next().expect("a backpack");
    assert_eq!(net.prefab_id, BACKPACK);
    assert_eq!((owner.player_name.as_deref(), owner.player_steam_id), (Some("player8"), 8));
    assert_eq!((inv.0.items.len(), inv.0.capacity), (held, held as i32));
    let items = inv.0.items.clone();
    let longest = items.iter().map(|i| crate::entity::world_item::despawn_duration(w, i)).fold(30.0, f32::max);
    assert_eq!(removal_time(w, bag), longest, "the backpack's ItemBasedDespawn (hunt-3 probe: 30 s empty)");
}

/// hunt-3: vanilla's corpses carry the sash as `Reserved5` and drop `parentID` once the dead
/// player who left is gone.
#[test]
fn the_corpse_shows_the_sash_and_names_its_player_only_while_it_lives() {
    use crate::entity::save::{SaveInfo, save};
    let mut f = Fight::new();
    let b = f.b();
    let b_id = f.h.sim.world().get::<Networkable>(b).unwrap().id.0;
    f.h.sim.world_mut().get_mut::<Player>(b).unwrap().set(crate::entity::sash::DISPLAY_SASH, true);
    kill_b(&mut f);
    let w = f.h.sim.world_mut();
    let corpse = w.query_filtered::<bevy_ecs::entity::Entity, bevy_ecs::query::With<PlayerCorpse>>().iter(w).next().unwrap();
    let saved = |f: &Fight| save(f.h.sim.world(), corpse, SaveInfo::disk(0.0, 0)).unwrap();
    let msg = saved(&f);
    assert_ne!(msg.base_entity.unwrap().flags & crate::base::flags::RESERVED5, 0);
    assert_eq!(msg.corpse.unwrap().parent_id.0, b_id);
    f.h.disconnect(2);
    f.h.advance(Duration::from_millis(100));
    assert_eq!(saved(&f).corpse.unwrap().parent_id.0, 0, "the dead player who left was killed");
}

/// hunt-11 s1: a player corpse is its prefab's `HumanBodyResourceDispenser` (plus the dead
/// player's `fat.animal`, absent from this fixture): a gathering hit takes from it, its health
/// follows the fraction gathered.
#[test]
fn a_hit_on_a_player_corpse_gathers_from_its_dispenser() {
    let mut files = super::damage_fixture::truth_files();
    let mut c: serde_json::Value = serde_json::from_str(&files[2]).unwrap();
    c["prefabs"].as_array_mut().unwrap().push(serde_json::json!({"prefabID": super::damage_fixture::CORPSE,
        "bounds": {"center": {"x": 0.0, "y": 0.0, "z": 0.0}, "extents": {"x": 1.0, "y": 1.0, "z": 1.0}},
        "components": [{"$type": "HumanBodyResourceDispenser", "$path": "", "gatherType": "Flesh",
            "containedItems": [{"amount": 8.0, "itemDef": "item:wood"}], "finishBonus": [],
            "maxDestroyFractionForFinishBonus": 0.2, "forceFullFinishBonus": false}]}));
    files[2] = c.to_string();
    let mut f = Fight::with(crate::sim::Content { truth: crate::truth::parse(&files).unwrap(), ..Default::default() });
    kill_b(&mut f);
    let a = player(&f.h, 1);
    let w = f.h.sim.world_mut();
    let corpse = w.query_filtered::<bevy_ecs::entity::Entity, bevy_ecs::query::With<PlayerCorpse>>().iter(w).next().unwrap();
    assert_eq!(w.get::<crate::gather::dispenser::Dispenser>(corpse).unwrap().contained.len(), 1);
    let wood = w.resource::<crate::truth::ItemDefinitions>().by_name("wood").unwrap().itemid;
    let before = crate::building::pay::get_amount(w, a, wood);
    let at = rsf_physics::Vec3::ZERO;
    let mut hit = crate::combat::hit::HitInfo::new_damage(Some(a), corpse, crate::combat::damage::SLASH, 25.0, at, at);
    hit.can_gather = true;
    crate::melee::on_attacked(w, corpse, &mut hit);
    assert!(crate::building::pay::get_amount(w, a, wood) > before, "the corpse gave wood");
    let health = crate::combat::state::health(w, corpse);
    assert!(health < 100.0 && health > 0.0, "{health}");
}

#[test]
fn a_user_that_died_and_left_rejoins_dead_until_it_respawns() {
    let mut f = Fight::new();
    kill_b(&mut f);
    f.h.disconnect(2);
    f.h.advance(Duration::from_millis(500));
    f.h.join(3, 8);
    let e = player(&f.h, 3);
    let p = f.h.sim.world().get::<Player>(e).unwrap();
    assert_eq!(p.lifestate, life::DEAD, "hasPreviousLife: no Respawn on the join");
    let respawn = rsf_net::ConsoleCommandC2S("respawn".into()).encode().unwrap();
    f.h.send(3, respawn);
    let p = f.h.sim.world().get::<Player>(e).unwrap();
    assert_eq!(p.lifestate, life::ALIVE);
    f.h.join(4, 9);
    let p = f.h.sim.world().get::<Player>(player(&f.h, 4)).unwrap();
    assert_eq!(p.lifestate, life::ALIVE, "a user that never died respawns at once");
}
