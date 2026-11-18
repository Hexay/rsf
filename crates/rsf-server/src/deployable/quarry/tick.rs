//! rsf-deploy's `QuarryEnv` over the world: the fuel storage's diesel, the hopper, `SetOn`.

use bevy_ecs::prelude::*;
use rsf_deploy::env::Env;
use rsf_deploy::quarry::{QuarryDef, QuarryEnv};

use super::{Quarry, fields, set_on};
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

pub struct WorldQuarry<'w> {
    pub world: &'w mut World,
    pub e: Entity,
}

impl Env for WorldQuarry<'_> {
    fn can_build(&mut self, _player: u64) -> bool {
        false
    }
}

impl QuarryEnv for WorldQuarry<'_> {
    fn use_diesel(&mut self) -> bool {
        let w = &mut *self.world;
        let diesel = w.resource::<ItemDefinitions>().by_name("diesel_barrel").map(|d| d.itemid);
        let Some(c) = w.get::<Quarry>(self.e).and_then(|q| q.fuel_storage) else { return false };
        let barrel = w.get::<LootInventory>(c).and_then(|inv| inv.0.items.iter().find(|it| Some(it.itemid) == diesel && it.amount >= 1).map(|it| it.uid));
        let Some(uid) = barrel else { return false };
        let n = crate::plugins::item_hooks::item_use_in(w, c, uid, 1);
        let Some(mut inv) = w.get_mut::<LootInventory>(c) else { return false };
        let Some(i) = inv.0.find(uid) else { return false };
        // Item.Remove's DoRemoves delay is not modelled: a spent barrel leaves at once.
        if crate::item::take::use_item(&mut inv.0.items[i], n) {
            inv.0.items.remove(i);
        }
        inv.0.dirty = true;
        true
    }

    fn to_hopper(&mut self, itemid: i32, amount: i32) -> bool {
        let w = &mut *self.world;
        let Some(hopper) = w.get::<Quarry>(self.e).and_then(|q| q.hopper) else { return false };
        let Some(item) = crate::item_create::create(w, itemid, amount) else { return true };
        let e = self.e;
        let Some(item) = crate::gather::give::through_hook(w, item, |w, h| crate::plugins::hooks::quarry_gather(w, e, h)) else { return true };
        let Some(LootInventory(mut c)) = w.entity_mut(hopper).take::<LootInventory>() else { return false };
        let moved = crate::loot::move_or_remove(w, Some(hopper), &mut c, item);
        w.entity_mut(hopper).insert(LootInventory(c));
        moved
    }

    fn set_on(&mut self, on: bool) {
        set_on(self.world, self.e, on);
    }
}

pub fn def(world: &World, e: Entity) -> Option<QuarryDef> {
    let f = fields(world, e)?;
    Some(QuarryDef {
        work_to_add: f.work_to_add,
        work_per_fuel: f.work_per_fuel,
        can_extract_liquid: f.can_extract_liquid,
        can_extract_solid: f.can_extract_solid,
    })
}
