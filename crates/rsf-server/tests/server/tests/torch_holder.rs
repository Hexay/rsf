//! The wall torch holder: a torch put in stands there, a player lights it and puts it out, and lit it wears.

use bevy_ecs::prelude::*;
use serde_json::json;

use super::car_lift_car::{id, spawn};
use super::damage_fixture::{Fight, player};
use super::held_tools::{CUFFS, SCRAP, call, content_with};
use super::metabolism_fixture::{give, rpc};
use crate::base::flags::{self, ON, RESERVED1, RESERVED4};
use crate::children::parented_children;
use crate::deployable::ctx;
use crate::entity::rpc_inventory::MOVE_ITEM;
use crate::loot::LootInventory;
use crate::math::Vec3;

const HOLDER: u32 = 0x7711_0001;
const TORCH: i32 = 9004;
const SWITCH: &str = "TorchDeployableLightSource.RequestTurnOnOff";

struct Wall {
    f: Fight,
    a: Entity,
    holder: Entity,
}

impl Wall {
    fn new() -> Self {
        let zero = json!({"x": 0.0, "y": 0.0, "z": 0.0});
        let content = content_with(|entities, components| {
            components.push(json!({"prefabID": HOLDER, "$rootScale": {"x": 1.0, "y": 1.0, "z": 1.0}, "components": [],
                "bounds": {"center": zero, "extents": {"x": 0.065, "y": 0.19, "z": 0.08}}}));
            entities.push(json!({"prefabID": HOLDER, "path": "assets/test/torchholder.prefab", "flags": 0,
                "type": "TorchDeployableLightSource",
                "typeChain": ["TorchDeployableLightSource", "StorageContainer", "DecayEntity", "BaseCombatEntity", "BaseEntity"],
                "fields": {"startHealth": 50.0, "inventorySlots": 1, "isLootable": true, "allowedContents": "Generic",
                    "onlyAcceptCategory": "All", "panelName": "generic_resizable", "BuiltInFxItems": ["item:torch"],
                    "AllowedTorches": [{"torch": "item:torch", "offset": {"x": 0.0, "y": 0.5, "z": 0.0}, "rotationOffset": zero}]}}));
        });
        let mut f = Fight::with(content);
        let a = player(&f.h, 1);
        let at = Vec3::new(f.a_pos.x, f.a_pos.y + 1.5, f.a_pos.z + 1.0);
        let holder = spawn(f.h.sim.world_mut(), HOLDER, at, None);
        Self { f, a, holder }
    }

    fn w(&mut self) -> &mut World {
        self.f.h.sim.world_mut()
    }

    /// Moves a new `itemid` of A's into the opened holder.
    fn put(&mut self, itemid: i32) {
        let (a, holder) = (self.a, self.holder);
        let (uid, _) = give(&mut self.f.h, 1, itemid, 1);
        crate::loot::panel::player_open_loot(self.w(), a, holder);
        let container = self.w().get::<LootInventory>(holder).unwrap().0.uid;
        let mut args = uid.to_le_bytes().to_vec();
        args.extend(container.to_le_bytes());
        args.push(0);
        args.extend(1u32.to_le_bytes());
        args.extend(0i32.to_le_bytes());
        let me = id(self.w(), a);
        self.f.h.send(1, rpc(me, MOVE_ITEM, args));
    }

    fn switch(&mut self, on: bool) {
        let holder = id(self.f.h.sim.world(), self.holder);
        call(&mut self.f, holder, SWITCH, vec![u8::from(on)]);
        self.f.wait(0.3);
    }

    /// In 0.1 s frames: a repeating invoke runs once a frame.
    fn run(&mut self, seconds: i32) {
        for _ in 0..seconds * 10 {
            self.f.wait(0.1);
        }
    }

    fn has(&self, flag: i32) -> bool {
        flags::has(self.f.h.sim.world(), self.holder, flag)
    }

    /// The holder's own torch, not the item's held entity.
    fn standing(&mut self) -> Option<Entity> {
        let holder = self.holder;
        let w = self.w();
        let mut own = parented_children(w, holder);
        own.retain(|&c| ctx::is(w, c, "TorchWeapon") && ctx::has(w, c, RESERVED1));
        assert!(own.len() < 2);
        own.pop()
    }

    fn condition(&self) -> Option<f32> {
        let c = &self.f.h.sim.world().get::<LootInventory>(self.holder).unwrap().0;
        c.items.iter().find(|i| i.position == 0)?.condition.map(|c| c.0)
    }
}

#[test]
fn a_torch_put_in_stands_in_the_holder_unlit() {
    let mut h = Wall::new();
    h.put(TORCH);
    let torch = h.standing().expect("a torch entity");
    assert!(h.has(RESERVED1) && h.has(RESERVED4) && !h.has(ON));
    assert!(!ctx::has(h.w(), torch, ON));
    let (holder, w) = (h.holder, h.w());
    let (base, at) = (crate::entity::bounds::position(w, holder).unwrap(),crate::children::parenting::world_pose(w, torch).unwrap().0);
    assert_eq!(at.y, base.y + 0.5, "the torch's offset");
}

#[test]
fn only_allowed_torches_go_in() {
    for other in [SCRAP, CUFFS] {
        let mut h = Wall::new();
        h.put(other);
        assert_eq!(h.f.h.sim.world().get::<LootInventory>(h.holder).unwrap().0.items.len(), 0);
    }
}

#[test]
fn a_player_lights_the_torch_and_puts_it_out() {
    let mut h = Wall::new();
    h.switch(true);
    assert!(!h.has(ON), "an empty holder does not light");
    h.put(TORCH);
    h.switch(true);
    let torch = h.standing().unwrap();
    assert!(h.has(ON) && ctx::has(h.w(), torch, ON));
    let full = h.condition().unwrap();
    h.run(3);
    let lit = h.condition().unwrap();
    assert!((full - lit - 3.0 / 12.0).abs() < 1e-3, "three ticks of 1/12: {full} {lit}");
    h.switch(false);
    let out = h.condition();
    assert!(!h.has(ON) && !ctx::has(h.w(), torch, ON));
    h.run(3);
    assert_eq!(h.condition(), out, "an unlit torch keeps");
}

#[test]
fn a_burnt_out_torch_leaves_the_holder_dark() {
    let mut h = Wall::new();
    h.put(TORCH);
    let holder = h.holder;
    h.w().get_mut::<LootInventory>(holder).unwrap().0.items[0].condition = Some((0.1, 100.0));
    h.switch(true);
    h.run(4);
    assert_eq!((h.standing(), h.condition()), (None, None));
    assert!(!h.has(ON) && !h.has(RESERVED1) && !h.has(RESERVED4));
}

#[test]
fn water_puts_the_torch_out() {
    let mut h = Wall::new();
    h.put(TORCH);
    h.switch(true);
    let (holder, class) = (h.holder, crate::deployable::electric::torch_holder::CLASS);
    assert!(crate::io::splash_targets::wants(h.w(), holder, class, 1));
    assert_eq!(crate::io::splash_targets::splash(h.w(), holder, class, 100), 10);
    assert!(!h.has(ON) && !crate::io::splash_targets::wants(h.w(), holder, class, 1));
}
