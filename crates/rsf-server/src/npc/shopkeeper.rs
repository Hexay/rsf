//! port: NPCShopKeeper — the InvisibleVendingMachine a shopkeeper sells through
//! (`invisibleVendingMachineRef`: a map's by `entity::init_flags::attach_shopkeepers`, one nested in a prefab by
//! `ChildDef::keeper`).

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use crate::deployable::display::vending_invisible;
use crate::entity::invoke::{self, Invoke};
use crate::entity::invoke_handler::invoke_randomized;
use crate::entity::invoke_lockstep;
use crate::item_physics::net_position;

/// `NPCShopKeeper.invisibleVendingMachineRef`.
#[derive(Component, Debug, Clone, Copy)]
pub struct VendingRef(pub Entity);

/// `NPCPlayer.SetAimDirection` for a shopkeeper (no attack entity): `LookRotation(aim, up)` into
/// its `ServerRotation`, which ours keeps in the transform (`entity::body_facing::rotation`).
/// `viewAngles` moves even when `ServerRotation` takes the turn as equal.
pub fn set_aim_direction(world: &mut World, keeper: Entity, new_aim: rsf_physics::Vec3) {
    if new_aim == rsf_physics::Vec3::ZERO {
        return;
    }
    use crate::math::unity::{inverse, mul};
    let q = crate::math::rot::look_rotation(new_aim, rsf_physics::Vec3::UP);
    // through `eyes.rotation` (unparented: identity products), which turns LookRotation's -0 into +0
    let parent = crate::entity::body_facing::parent_rotation(world, keeper);
    let eyes = mul(parent, mul(inverse(parent), q));
    if let Some(mut g) = world.get_mut::<Greeter>(keeper) {
        g.view_angles = Some(crate::math::unity::euler_angles(eyes));
    }
    crate::entity::hierarchy_port::set_server_rotation(world, keeper, eyes);
}

/// BasePlayer.GetNetworkRotation's `eulerAngles` for a keeper ours turned: `Euler(viewAngles)`. None for any
/// other NPC: a recorded or loaded `baseEntity.rot` already went through it, and a second trip moves it by ulps.
pub fn network_rotation(world: &World, e: Entity) -> Option<crate::math::Vec3> {
    use crate::math::unity::{euler, euler_angles};
    let view = world.get::<Greeter>(e)?.view_angles?;
    Some(euler_angles(euler(view)).into())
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
const GREETING_REPEAT: f32 = 5.0;
const SERVER_INIT: &str = "NPCShopKeeper.ServerInit";

/// What ServerInit leaves for `Greeting`: its drawn invoke (its repeat is 5) and the state it reads.
#[derive(Component, Debug, Clone, Copy)]
pub struct Greeter {
    initial: f32,
    random: f32,
    /// `initialFacingDir`.
    facing: rsf_physics::Vec3,
    /// `lastWavedAtPlayer`, by net id.
    last_waved_at: Option<u64>,
    /// `viewAngles` as `SetAimDirection` last set it; None until ours turns the keeper.
    /// TODO(exact): a loaded keeper's ServerInit sets it too.
    view_angles: Option<rsf_physics::Vec3>,
}

#[crate::probe::hit]
/// port: NPCShopKeeper.ServerInit's tail — `InvokeRandomized(Greeting, Random.Range(5f, 10f), 5f,
/// Random.Range(0f, 2f))`, after its base's EquipLoadout (`spawn_group::restored_kit`), closing the
/// recorded ServerInit call: a loaded keeper's.
pub fn server_init_greeting(world: &mut World, keeper: Entity) {
    net_position::start_loaded(world, keeper);
    let Greeter { initial, .. } = greeter(world, keeper);
    if invoke_lockstep::on_handler(world) {
        return;
    }
    // a window save's keeper was mid-run: its recorded due, none in a recording without them
    let mid_run = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    if let Some(delay) = invoke_lockstep::saved_delay(world, keeper, GREETING).or((!mid_run).then_some(initial)) {
        invoke::schedule_repeating(world, keeper, Invoke::ShopkeeperGreeting, delay);
    }
}

/// port: NPCShopKeeper.ServerInit after its base's, for a keeper spawned while the server runs.
#[crate::probe::hit]
pub fn server_init(world: &mut World, keeper: Entity) {
    net_position::start_synced_late(world, keeper);
    invoke_randomized(world, keeper, "NPCShopKeeper.DelayedSleepEnd", 3.0, -1.0, 0.0);
    let Greeter { initial, random, facing, .. } = greeter(world, keeper);
    set_aim_direction(world, keeper, facing);
    if invoke_lockstep::on_handler(world) {
        invoke_randomized(world, keeper, GREETING, initial, GREETING_REPEAT, random);
    } else {
        let delay = super::greeting_pins::next_run(world, keeper).unwrap_or(initial);
        invoke::schedule_repeating(world, keeper, Invoke::ShopkeeperGreeting, delay);
    }
}

/// port: NPCShopKeeper.PostInitShared of one spawned while the server runs; a rented shop's is linked before its Spawn.
#[crate::probe::hit]
pub fn post_init_shared(world: &mut World, keeper: Entity) {
    if world.get::<VendingRef>(keeper).is_some() {
        return;
    }
    let at = crate::entity::bounds::world_frame(world, keeper).0;
    let Some(machine) = vending_invisible::get_machine_at_position(world, 1.0, at) else { return };
    attach_machine(world, keeper, machine);
    crate::deployable::ctx::update(world, machine);
}

/// PostInitShared's `invisibleVendingMachineRef.Set(machine)` and `machine.SetAttachedNPC(this)`.
pub fn attach_machine(world: &mut World, keeper: Entity, machine: Entity) {
    world.entity_mut(keeper).insert(VendingRef(machine));
    vending_invisible::set_attached_npc(world, machine, keeper);
}

fn greeter(world: &mut World, keeper: Entity) -> Greeter {
    let initial = crate::rand::range(world, SERVER_INIT, 5.0, 10.0);
    let drawn = crate::rand::range(world, SERVER_INIT, 0.0, 2.0);
    let random = invoke_lockstep::saved_random(world, keeper, GREETING).unwrap_or(drawn);
    crate::rand::end_call(world, SERVER_INIT);
    // `transform.rotation`, a parented keeper's `localRotation`
    let facing = crate::entity::hierarchy_port::local_rotation(world, keeper).rotate(rsf_physics::v3(0.0, 0.0, 1.0));
    let g = Greeter { initial, random, facing, last_waved_at: None, view_angles: None };
    world.entity_mut(keeper).insert(g);
    g
}

/// `Greeting` off lockstep's handler, its next run as `InvokeHandlerBase.DoTick` sets it.
pub fn greeting_invoke(world: &mut World, keeper: Entity) {
    let Some(&Greeter { random, .. }) = world.get::<Greeter>(keeper) else { return };
    // the start frame's list took it over (`greeting_rows`)
    if world.contains_resource::<crate::entity::invoke_handler::InvokeHandler>() {
        return;
    }
    match super::greeting_pins::next_run(world, keeper) {
        Some(delay) => invoke::repeat_in(world, keeper, Invoke::ShopkeeperGreeting, delay),
        None => invoke_lockstep::rearm_jittered(world, keeper, Invoke::ShopkeeperGreeting, GREETING, (GREETING_REPEAT, random)),
    }
    greeting(world, keeper);
}

/// Every keeper's ServerInit `Greeting` invoke as lockstep start-list rows.
pub fn greeting_rows(world: &mut World) -> Vec<crate::determinism::boot_queue::Row> {
    let keepers: Vec<(Entity, u64, Greeter)> =
        world.query::<(Entity, &crate::entity::Networkable, &Greeter)>().iter(world).map(|(e, n, g)| (e, n.id.0, *g)).collect();
    let world: &World = world;
    keepers
        .into_iter()
        .filter_map(|(e, id, Greeter { initial, random, .. })| {
            let key = crate::entity::invoke_handler::Key::named(e, GREETING);
            crate::determinism::boot_queue::row(world, crate::entity::invoke_handler::InvokeAction { key, id, initial, repeat: GREETING_REPEAT, random })
        })
        .collect()
}

const WAVE: i32 = 4;

/// The `Greeting` invoke's body over the keeper's group
/// (`deployable::small::npc_vending_port::greeting` decides).
pub fn greeting(world: &mut World, keeper: Entity) {
    use crate::deployable::small::npc_vending_port::{GreetCandidate, greeting};
    use crate::entity::{bounds, close_connections, guards};
    let Some(&Greeter { facing, last_waved_at, .. }) = world.get::<Greeter>(keeper) else { return };
    let group = world.get::<crate::entity::Networkable>(keeper).and_then(|n| n.group);
    let at = bounds::world_frame(world, keeper).0;
    let close = close_connections::group_has_close_connections(world, group, at.into(), 10.0);
    if !close {
        return;
    }
    let eyes = bounds::eyes_position(world, keeper);
    let subscribers: Vec<GreetCandidate> = close_connections::group_players(world, group)
        .into_iter()
        .map(|p| GreetCandidate {
            id: crate::deployable::ctx::net_id(world, p),
            distance: bounds::distance(world, p, at),
            eligible: p != keeper && !super::is(world, p),
            visible: guards::is_visible_from(world, p, eyes, f32::INFINITY),
            eyes: bounds::eyes_position(world, p),
        })
        .collect();
    let Some(r) = greeting(Some(eyes), close, &subscribers, last_waved_at, facing) else { return };
    if r.waved_at.is_some() {
        notify_event(world, keeper, WAVE);
    }
    set_aim_direction(world, keeper, r.aim);
    if let Some(mut g) = world.get_mut::<Greeter>(keeper) {
        g.last_waved_at = r.last_waved_at;
    }
}

/// port: NPCShopKeeper.NotifyEvent — `ClientNotifyShopEvent(event)` to the network group.
#[crate::probe::hit]
pub fn notify_event(world: &mut World, keeper: Entity, shop_event: i32) {
    crate::deployable::ctx::rpc_group(world, keeper, "ClientNotifyShopEvent", crate::deployable::ctx::Args::new().i32(shop_event));
}

/// NPCShopKeeper.Save's `shopKeeper`; a loaded keeper's record holds its own.
pub fn save(world: &World, keeper: Entity, msg: &mut ProtoEntity) {
    if !crate::deployable::ctx::is(world, keeper, "NPCShopKeeper") {
        return;
    }
    let linked = world.get::<VendingRef>(keeper).map(|r| crate::deployable::ctx::net_id(world, r.0));
    if linked.is_some() || msg.shop_keeper.is_none() {
        msg.shop_keeper = Some(Box::new(crate::deployable::small::npc_vending_port::shop_keeper_save(linked.unwrap_or(0))));
    }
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
