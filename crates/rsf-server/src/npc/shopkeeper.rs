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

pub const GREETING: &str = "NPCShopKeeper.Greeting";
const SERVER_INIT: &str = "NPCShopKeeper.ServerInit";

/// ServerInit's drawn `Greeting` invoke: (initial, random); its repeat is 5.
#[derive(Component, Debug, Clone, Copy)]
pub struct GreetingInvoke(pub f32, pub f32);

#[crate::probe::hit]
/// port: NPCShopKeeper.ServerInit's tail — `InvokeRandomized(Greeting, Random.Range(5f, 10f), 5f,
/// Random.Range(0f, 2f))`, after its base's EquipLoadout (`spawn_group::restored_kit`), closing the
/// recorded ServerInit call. TODO(exact): a fresh world's keepers (map spawn) don't draw it.
pub fn server_init_greeting(world: &mut World, keeper: Entity) {
    let initial = crate::rand::range(world, SERVER_INIT, 5.0, 10.0);
    let random = crate::rand::range(world, SERVER_INIT, 0.0, 2.0);
    crate::rand::end_call(world, SERVER_INIT);
    world.entity_mut(keeper).insert(GreetingInvoke(initial, random));
}

/// Every keeper's ServerInit `Greeting` invoke as lockstep start-list rows.
pub fn greeting_rows(world: &mut World) -> Vec<crate::determinism::boot_queue::Row> {
    let keepers: Vec<(Entity, u64, GreetingInvoke)> =
        world.query::<(Entity, &crate::entity::Networkable, &GreetingInvoke)>().iter(world).map(|(e, n, g)| (e, n.id.0, *g)).collect();
    let world: &World = world;
    keepers
        .into_iter()
        .filter_map(|(e, id, GreetingInvoke(initial, random))| {
            let key = crate::entity::invoke_handler::Key::named(e, GREETING);
            crate::determinism::boot_queue::row(world, crate::entity::invoke_handler::InvokeAction { key, id, initial, repeat: 5.0, random })
        })
        .collect()
}

/// The `Greeting` invoke: its early out only (no draws), false when no connection is within
/// 10 m. TODO(exact): vanilla's check is the keeper's net group's; the wave itself
/// (`deployable::small::npc_vending_port::greeting`; needs the keeper's `lastWavedAtPlayer`).
pub fn greeting(world: &World, keeper: Entity) -> bool {
    world.get::<crate::entity::Transform>(keeper).is_some_and(|t| crate::entity::close_connections::has_close_connections(world, t.position, 10.0))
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
