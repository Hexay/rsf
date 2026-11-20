//! port: NPCShopKeeper — the InvisibleVendingMachine a shopkeeper sells through
//! (`invisibleVendingMachineRef`, linked by `entity::init_flags::attach_shopkeepers`).

use bevy_ecs::prelude::*;

/// `NPCShopKeeper.invisibleVendingMachineRef`.
#[derive(Component, Debug, Clone, Copy)]
pub struct VendingRef(pub Entity);

/// `NPCPlayer.SetAimDirection` for a shopkeeper (no attack entity): `LookRotation(aim, up)` into
/// its `ServerRotation`, which ours keeps in the transform (`entity::body_facing::rotation`).
pub fn set_aim_direction(world: &mut World, keeper: Entity, new_aim: rsf_physics::Vec3) {
    if new_aim == rsf_physics::Vec3::ZERO {
        return;
    }
    use crate::math::unity::{inverse, mul};
    let q = crate::math::rot::look_rotation(new_aim, rsf_physics::Vec3::UP);
    // through `eyes.rotation` (unparented: identity products), which turns LookRotation's -0 into +0
    let eyes = mul(rsf_physics::Quat::IDENTITY, mul(inverse(rsf_physics::Quat::IDENTITY), q));
    let stored = crate::entity::bounds::StoredRotation::new(eyes);
    let Some(mut t) = world.get_mut::<crate::entity::Transform>(keeper) else { return };
    t.rotation = stored.euler;
    world.entity_mut(keeper).insert(stored);
}

// a shopkeeper turns (`set_aim_direction`); its pre pose is held by the bench (`StoredRotation`)
crate::probe::inventory::submit! {
    crate::watch::Field {
        path: "transform.rotation",
        read: |w, e| crate::deployable::ctx::is(w, e, "NPCShopKeeper").then(|| crate::probe::V::from(crate::entity::bounds::transform_rotation(w, e))),
        set: None,
    }
}

/// port: NPCShopKeeper.NotifyEvent — `ClientNotifyShopEvent(event)` to the network group.
#[crate::probe::hit]
pub fn notify_event(world: &mut World, keeper: Entity, shop_event: i32) {
    crate::deployable::ctx::rpc_group(world, keeper, "ClientNotifyShopEvent", crate::deployable::ctx::Args::new().i32(shop_event));
}

/// port: NPCShopKeeper.GetVendingMachine — the linked machine, else a loaded save's
/// `shopKeeper.vendingRef`.
#[crate::probe::hit]
pub fn get_vending_machine(world: &World, keeper: Entity) -> Option<Entity> {
    let m = match world.get::<VendingRef>(keeper) {
        Some(r) => r.0,
        None => {
            let id = world.get::<crate::entity::saved::Restored>(keeper)?.0.shop_keeper.as_ref()?.vending_ref.0;
            crate::farming::entity_of(world, id)?
        }
    };
    (world.get_entity(m).is_ok() && crate::deployable::ctx::is(world, m, "InvisibleVendingMachine")).then_some(m)
}
