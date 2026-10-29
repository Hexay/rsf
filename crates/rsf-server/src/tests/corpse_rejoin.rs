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

fn kill_b(f: &mut Fight) {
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
    assert_eq!(removal_time(w, bag), 300.0 * 16.0 * 2.0, "no ItemBasedDespawn on the backpack");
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
