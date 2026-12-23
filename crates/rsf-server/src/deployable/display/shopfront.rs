//! `ShopFront` trades on `rsf_deploy::vending::shopfront`: `AcceptClicked`, `CancelClicked`, the
//! `CompleteTrade` invoke. The traders (`vendorPlayer`, `customerPlayer`) are set by
//! `PlayerOpenLoot`, not ported yet (the scenario sets them).

use bevy_ecs::prelude::*;
use rsf_deploy::env::Env;
use rsf_deploy::vending::shopfront::{self as sf, ShopEnv, ShopFront};

use super::{Timer, timer};
use crate::deployable::ctx::{self, Rpc};
use crate::entity::bounds::world_frame;
use crate::entity::inventory::PlayerInventory;
use crate::entity::rpc_server::RpcError;
use crate::farming::entity_of;
use crate::loot::{CustomerInventory, LootInventory};
use crate::truth::ItemDefinitions;

/// `vendorPlayer` / `customerPlayer` (net ids).
#[derive(Component, Debug, Clone, Copy, Default)]
pub struct Traders {
    pub vendor: Option<u64>,
    pub customer: Option<u64>,
}

struct World2<'w>(&'w mut World);

impl Env for World2<'_> {
    fn can_build(&mut self, _player: u64) -> bool {
        false
    }
}

impl ShopEnv for World2<'_> {
    fn right_dot(&mut self, s: u64, player: u64) -> f32 {
        let pose = |id| entity_of(self.0, id).map(|e| world_frame(self.0, e));
        let (Some((a, q)), Some((b, _))) = (pose(s), pose(player)) else { return 0.0 };
        let right = q.rotate(rsf_physics::v3(1.0, 0.0, 0.0));
        let d = [b.x - a.x, b.y - a.y, b.z - a.z];
        let mag = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if mag <= 1e-5 {
            return 0.0;
        }
        right.x * (d[0] / mag) + right.y * (d[1] / mag) + right.z * (d[2] / mag)
    }

    fn invoke(&mut self, ent: u64, _method: &'static str, delay: f32) {
        if let Some(e) = entity_of(self.0, ent) {
            ctx::invoke(self.0, e, timer(Timer::CompleteTrade), delay);
        }
    }

    fn cancel_invoke(&mut self, ent: u64, _method: &'static str) {
        if let Some(e) = entity_of(self.0, ent) {
            ctx::cancel(self.0, e, timer(Timer::CompleteTrade));
        }
    }

    fn slot(&mut self, s: u64, customer: bool, slot: i32) -> Option<u64> {
        let e = entity_of(self.0, s)?;
        let c = if customer { &self.0.get::<CustomerInventory>(e)?.0 } else { &self.0.get::<LootInventory>(e)?.0 };
        c.slot(slot).map(|i| c.items[i].uid)
    }

    fn give(&mut self, player: u64, s: u64, customer: bool, uid: u64) {
        let (Some(e), Some(p)) = (entity_of(self.0, s), entity_of(self.0, player)) else { return };
        let item = if customer {
            self.0.get_mut::<CustomerInventory>(e).and_then(|mut c| c.0.remove(uid))
        } else {
            self.0.get_mut::<LootInventory>(e).and_then(|mut c| c.0.remove(uid))
        };
        let Some(item) = item else { return };
        self.0.resource_scope(|world, defs: Mut<ItemDefinitions>| {
            if let Some(mut inv) = world.get_mut::<PlayerInventory>(p) {
                let _ = inv.containers.give(&defs, item, None);
            }
        });
    }

    fn container_flags(&mut self, s: u64, customer: bool, flags: i32) {
        let Some(e) = entity_of(self.0, s) else { return };
        if customer {
            if let Some(mut c) = self.0.get_mut::<CustomerInventory>(e) {
                c.0.flags = flags;
                c.0.dirty = true;
            }
        } else if let Some(mut c) = self.0.get_mut::<LootInventory>(e) {
            c.0.flags = flags;
            c.0.dirty = true;
        }
    }
}

/// `f` on `e`'s trade: flags, sides' lock flags and traders read before; changed flags set
/// (`SendNetworkUpdate`) and traders stored after.
pub fn with_shop<R>(world: &mut World, e: Entity, f: impl FnOnce(&mut dyn ShopEnv, &mut ShopFront) -> R) -> Option<R> {
    let t = world.get::<Traders>(e).copied().unwrap_or_default();
    let before = ctx::flags(world, e);
    let mut s = ShopFront {
        id: ctx::net_id(world, e),
        flags: before,
        vendor: t.vendor,
        customer: t.customer,
        vendor_inv_flags: world.get::<LootInventory>(e)?.0.flags,
        customer_inv_flags: world.get::<CustomerInventory>(e)?.0.flags,
        capacity: world.get::<LootInventory>(e)?.0.capacity,
        angle_dot: 1.0 - ctx::prefab(world, e)?.fields.base.max_use_angle / 90.0,
    };
    let r = f(&mut World2(world), &mut s);
    let changed = before ^ s.flags;
    for bit in (0..31).map(|b| 1 << b).filter(|b| changed & b != 0) {
        ctx::set_local(world, e, bit, s.flags & bit != 0);
    }
    if changed != 0 {
        ctx::update(world, e);
    }
    // only a shop front that had traders carries the component (archetype moves reorder queries)
    if (s.vendor, s.customer) != (t.vendor, t.customer) {
        world.entity_mut(e).insert(Traders { vendor: s.vendor, customer: s.customer });
    }
    Some(r)
}

/// `ShopFront.LootEligable` (`rsf_deploy`).
pub fn loot_eligable(world: &mut World, e: Entity, player: Entity) -> bool {
    let p = ctx::net_id(world, player);
    with_shop(world, e, |env, s| sf::loot_eligable(env, s, Some(p))).unwrap_or(false)
}

/// port: ShopFront.AcceptClicked
#[crate::probe::hit]
pub fn accept_clicked(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let p = ctx::net_id(world, rpc.player);
    with_shop(world, rpc.target, |env, s| sf::accept_clicked(env, s, Some(p)));
    Ok(())
}

/// port: ShopFront.CancelClicked
#[crate::probe::hit]
pub fn cancel_clicked(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let p = ctx::net_id(world, rpc.player);
    with_shop(world, rpc.target, |env, s| sf::cancel_clicked(env, s, Some(p)));
    Ok(())
}

/// port: ShopFront.CompleteTrade (the invoke), then `SendNetworkUpdate`.
#[crate::probe::hit]
pub fn complete_trade(world: &mut World, e: Entity) {
    with_shop(world, e, sf::complete_trade);
    ctx::update(world, e);
}
