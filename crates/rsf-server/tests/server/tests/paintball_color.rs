//! `PaintballGun.Server_PaintballColorChanged` on a held hammer retyped as the gun.

use bevy_ecs::prelude::Entity;

use super::base_harness::*;
use super::building_harness::*;
use super::privilege::entity;
use crate::entity::inventory::PlayerInventory;
use crate::guns::magazine::Magazine;
use crate::item::moves::{BELT, WEAR};
use crate::truth::{ItemDefinitions, Prefabs, StringPool};

const COLOR_CHANGED: u32 = 3_661_258_788;
const GUN_ITEM: i32 = -707_792_719;
const OVERALLS_ITEM: i32 = -1_014_934_560;

struct Gun {
    b: Builder,
    held: u64,
    item: u64,
    wood: i32,
}

/// Player 1 with the gun drawn, `contents` of wood in its magazine, and worn overalls.
fn gun(contents: i32) -> Gun {
    let (mut b, _) = base(0.0, 0.0, 50);
    let (item, held) = hold_item(&mut b, "hammer");
    let (e, me) = (entity(&b, held).unwrap(), b.player());
    let (suit, _) = b.give("wood", 1, BELT);
    let w = b.h.sim.world_mut();
    w.resource_mut::<StringPool>().insert("Client_ReceivePaintballColorUpdate", 0x7100_0012);
    let prefab = w.get::<crate::entity::Networkable>(e).unwrap().prefab_id;
    let mut prefabs = w.resource_mut::<Prefabs>();
    let p = prefabs.get_mut(prefab).unwrap();
    p.type_name = "PaintballGun".into();
    p.chain.splice(0..0, ["PaintballGun".to_owned(), "BaseProjectile".to_owned()]);
    let wood = w.resource::<ItemDefinitions>().by_name("wood").unwrap().itemid;
    w.entity_mut(e).insert(Magazine { capacity: 30, contents, ammo_type: wood, ammo_types: 0 });
    let mut inv = w.get_mut::<PlayerInventory>(me).unwrap();
    let mut worn = inv.containers.0[BELT].remove(suit).unwrap();
    (worn.itemid, worn.position) = (OVERALLS_ITEM, 0);
    inv.containers.0[WEAR].items.push(worn);
    let (c, i) = inv.containers.find(item).unwrap();
    inv.containers.0[c].items[i].itemid = GUN_ITEM;
    Gun { b, held, item, wood }
}

impl Gun {
    fn pick(&mut self, color: i32) -> Vec<i32> {
        let ps = rpc(&mut self.b, self.held, COLOR_CHANGED, color.to_le_bytes().to_vec());
        let told = rpcs(&ps, &self.b, "Client_ReceivePaintballColorUpdate");
        told.iter().map(|r| i32::from_le_bytes(r.args[..].try_into().unwrap())).collect()
    }

    fn entity(&self) -> Entity {
        entity(&self.b, self.held).unwrap()
    }

    /// The gun's and the overalls' colour.
    fn colors(&self) -> [i32; 2] {
        let inv = self.b.h.sim.world().get::<PlayerInventory>(self.b.player()).unwrap();
        let of = |i: &crate::item::Item| i.instance_data.as_ref().map_or(0, |d| d.data_int);
        [of(inv.containers.item(self.item).unwrap()), of(&inv.containers.0[WEAR].items[0])]
    }
}

#[test]
fn a_picked_color_goes_on_the_gun_the_overalls_and_the_player() {
    let mut g = gun(0);
    assert_eq!(g.pick(3), [3]);
    assert_eq!(g.colors(), [3, 3]);
    let me = g.b.player();
    let info = crate::entity::save::SaveInfo { for_connection: crate::net::ConnId(2), time: 0.0, frame: 0, for_disk: false, real: None };
    let msg = crate::entity::save::save(g.b.h.sim.world(), me, info).unwrap();
    assert_eq!(msg.base_player.unwrap().paintball_color, 3, "every viewer's snapshot");
    assert!(g.pick(3).is_empty(), "the same colour");
    assert_eq!(g.pick(9), [4], "clamped");
    assert_eq!(g.pick(-1), [0]);
}

#[test]
fn loaded_paintballs_go_back_to_the_inventory() {
    let mut g = gun(12);
    let before = g.b.amount(g.wood);
    g.pick(2);
    assert_eq!(g.b.amount(g.wood), before + 12);
    assert_eq!(g.b.h.sim.world().get::<Magazine>(g.entity()).unwrap().contents, 0);
}

#[test]
fn a_holstered_gun_is_refused() {
    let mut g = gun(5);
    let me = g.b.player();
    crate::entity::inventory::update_active_item(g.b.h.sim.world_mut(), me, 0);
    assert!(g.pick(2).is_empty());
    assert_eq!(g.colors(), [0, 0]);
    assert_eq!(g.b.h.sim.world().get::<Magazine>(g.entity()).unwrap().contents, 5);
}
