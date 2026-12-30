//! `EasterBasket.ThrowEgg` through the client's RPC.

use bevy_ecs::prelude::*;
use serde_json::json;

use super::damage_fixture::{Fight, player};
use super::held_tools::{SCRAP, call, content_and_items, holding_in};
use super::metabolism_fixture::give;
use super::weapons_fixture::hold;
use crate::combat::data::CombatData;
use crate::entity::Networkable;
use crate::entity::inventory::PlayerInventory;
use crate::weapons::explosive::Explosive;
use crate::weapons::flight::Body;

const BASKET: i32 = 9101;
const EGG: u32 = 0x7715_0001;
const EGG_PATH: &str = "assets/test/egg.prefab";

fn basket() -> (Fight, u64, u64) {
    let path = "assets/test/basket.entity.prefab";
    let item = json!({"itemid": BASKET, "shortname": "easterbasket", "stackable": 1, "flags": "0", "itemType": "Generic",
        "category": "Weapon", "condition": {"enabled": true, "max": 100.0},
        "components": [{"$type": "ItemModEntity", "entityPrefab": path, "playerOnlyEntity": false}]});
    let content = content_and_items(
        |entities, _| {
            entities.push(json!({"prefabID": 0x7715_0002, "path": path, "type": "EasterBasket",
                "typeChain": ["EasterBasket", "AttackEntity", "HeldEntity", "BaseEntity"],
                "fields": {"handBone": "r_prop", "ammoType": "item:scrap", "eggProjectile": EGG_PATH}}));
            entities.push(json!({"prefabID": EGG, "path": EGG_PATH, "type": "SeasonalTimedExplosive",
                "typeChain": ["SeasonalTimedExplosive", "TimedExplosive", "BaseEntity"], "fields": {"timerAmountMin": 5.0, "timerAmountMax": 5.0}}));
        },
        vec![item],
    );
    let (mut f, uid, held) = holding_in(content, BASKET);
    let bodies = json!({"prefabs": [{"prefabID": EGG, "layer": 0, "colliders": [], "serverProjectileType": "ServerProjectile",
        "serverProjectile": {"speed": 20.0, "gravityModifier": 1.0, "runSpawnHitChecks": 0}}]});
    let bodies = crate::weapons::data::parse(&bodies.to_string()).unwrap();
    f.h.sim.world_mut().resource_mut::<CombatData>().explosives.extend(bodies);
    hold(&mut f, uid, 2.0);
    (f, uid, held)
}

/// The eggs a throw adds, a frame after the last one.
fn throw(f: &mut Fight, held: u64, args: Vec<u8>) -> Vec<Entity> {
    f.wait(0.1);
    let before = eggs(f);
    call(f, held, "EasterBasket.ThrowEgg", args);
    eggs(f).into_iter().filter(|e| !before.contains(e)).collect()
}

/// "from my eyes".
fn from_eyes() -> Vec<u8> {
    let mut args = vec![0; 24];
    args.push(1);
    args
}

fn eggs(f: &mut Fight) -> Vec<Entity> {
    let w = f.h.sim.world_mut();
    w.query::<(Entity, &Networkable)>().iter(w).filter(|(_, n)| n.prefab_id == EGG).map(|(e, _)| e).collect()
}

fn state(f: &Fight, basket: u64, ammo: u64) -> (f32, Option<i32>) {
    let inv = &f.h.sim.world().get::<PlayerInventory>(player(&f.h, 1)).unwrap().containers;
    (inv.item(basket).unwrap().condition.unwrap().0, inv.item(ammo).map(|i| i.amount))
}

#[test]
fn a_thrown_egg_flies_and_costs_an_egg_and_some_basket() {
    let (mut f, uid, held) = basket();
    let (ammo, _) = give(&mut f.h, 1, SCRAP, 2);
    let [egg] = throw(&mut f, held, from_eyes())[..] else { panic!("one egg") };
    let (left, amount) = state(&f, uid, ammo);
    assert_eq!(amount, Some(1));
    assert!((98.0..=99.0).contains(&left), "{left}");
    let a = player(&f.h, 1);
    let w = f.h.sim.world();
    assert_eq!(w.get::<Explosive>(egg).unwrap().creator, Some(a));
    let v = w.get::<Body>(egg).unwrap().velocity;
    assert!((v.length() - 20.0).abs() < 1.0, "{v:?}");
    let thrown = throw(&mut f, held, from_eyes()).len();
    assert_eq!((thrown, state(&f, uid, ammo).1), (1, None), "no cooldown, the last egg");
    // `GetAmmo` still finds the used-up stack until the heartbeat's `ItemManager.DoRemoves`
    f.wait(1.1);
    assert_eq!(throw(&mut f, held, from_eyes()), [], "none left");
}

#[test]
fn an_origin_away_from_the_player_wastes_the_egg() {
    let (mut f, uid, held) = basket();
    let (ammo, _) = give(&mut f.h, 1, SCRAP, 2);
    let mut args: Vec<u8> = [500.0f32, 1.0, 500.0, 0.0, 0.0, 1.0].iter().flat_map(|v| v.to_le_bytes()).collect();
    args.push(0);
    assert_eq!(throw(&mut f, held, args), []);
    assert_eq!(state(&f, uid, ammo), (100.0, Some(1)));
}
