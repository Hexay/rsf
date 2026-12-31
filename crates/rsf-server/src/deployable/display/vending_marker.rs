//! `VendingMachineMapMarker`: the marker side of `rsf_deploy::vending::update_map_marker` — a
//! player machine's marker spawned while it broadcasts and killed after; an NPC machine's is its
//! template child (`children`), linked on first use. The marker's `Save` (`vendingMachine`).

use bevy_ecs::prelude::*;
use rsf_deploy::vending::{Machine, Marker, MarkerEnv, flags::BUSY};
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, VendingMachine as VendingProto, VendingMachineSellOrderContainer};

use super::vending::Vending;
use super::vending_env::WorldEnv;
use super::vending_save::proto_order;
use crate::base::flags::RESERVED3;
use crate::children::SpawnedBy;
use crate::deployable::ctx;
use crate::entity::msg_pool::pooled_vending_token;
use crate::entity::saved::Restored;
use crate::entity::{NetIds, NetIndex, Networkable, Transform};
use crate::farming::entity_of;
use crate::sim::SimTime;
use crate::truth::Prefabs;

/// `VendingMachine.mapMarkerPrefab`.
const MARKER_PREFAB: &str = "assets/prefabs/deployable/vendingmachine/vending_mapmarker.prefab";

/// `markerShopName`, `server_vendingMachine` (net id).
#[derive(Component, Debug, Clone, Default)]
pub struct VendMarker {
    pub shop_name: String,
    pub vm: Option<u64>,
}

/// `e`'s map marker child from its template (`children::spawn_for*`), if spawned.
pub fn template_marker(world: &mut World, e: Entity) -> Option<u64> {
    let kids = crate::children::children_of(world, e);
    kids.into_iter().find(|&c| ctx::is(world, c, "VendingMachineMapMarker")).map(|c| ctx::net_id(world, c))
}

#[crate::probe::hit]
/// port: VendingMachine.IsInUnopenedDeepSea — at `at` (`IsInDeepSeaCached`: machines don't move).
pub fn in_unopened_deep_sea(world: &mut World, at: rsf_physics::Vec3) -> bool {
    crate::deep_sea::is_inside_deep_sea(at) && crate::deep_sea::instance(world).is_some_and(|d| !ctx::has(world, d, crate::base::flags::OPEN))
}

/// Whether `prefab` is a vending machine's map marker (a template child [`in_unopened_deep_sea`]
/// hides: the machine's ServerInit made none there).
pub fn is_marker(world: &World, prefab: u32) -> bool {
    world.resource::<Prefabs>().get(prefab).is_some_and(|p| p.is("VendingMachineMapMarker"))
}

#[crate::probe::hit]
/// port: NPCVendingMachine.RefreshDeepSeaMapMarkers (DeepSeaManager.OnFlagsChanged on an Open
/// change) — every NPC machine in the deep sea re-runs UpdateMapMarker, in registration order.
pub fn refresh_deep_sea_map_markers(world: &mut World) {
    let mut q = world.query::<(Entity, &Networkable, &Vending, &Transform)>();
    let mut es: Vec<(u64, Entity)> = q
        .iter(world)
        .filter(|(_, _, v, t)| v.m.npc.is_some() && crate::deep_sea::is_inside_deep_sea(t.position.into()))
        .map(|(e, n, _, _)| (n.id.0, e))
        .collect();
    es.sort_unstable();
    for (_, e) in es {
        super::vending_env::with_machine(world, e, |env, m| rsf_deploy::vending::update_map_marker(env, m, false));
    }
}

/// `CreateEntity(mapMarkerPrefab, position, identity)`: unsaved, dies with the machine; spawned
/// (`ServerInit`, first snapshot) by [`MarkerEnv::spawn_or_update_marker`].
fn create(world: &mut World, vm: Entity) -> Option<u64> {
    let prefab = world.resource::<Prefabs>().id_of(MARKER_PREFAB)?;
    let info = world.resource::<Prefabs>().get(prefab)?.clone();
    let position = world.get::<Transform>(vm)?.position;
    let id = world.resource_mut::<NetIds>().take();
    let net = Networkable { id, prefab_id: prefab, group: None, creation_frame: world.resource::<SimTime>().frame };
    let tf = Transform { position, rotation: crate::math::Vec3::ZERO };
    let template = Restored(crate::entity::spawn::network_template(world, prefab, &info));
    let e = world.spawn((net, tf, template, crate::persist::save_list::Unsaved, SpawnedBy(vm), VendMarker::default())).id();
    world.resource_mut::<NetIndex>().0.insert(id, e);
    let group = crate::entity::regroup::grid_group(world, e);
    crate::entity::groups::switch_group(world, e, group);
    Some(id.0)
}

impl MarkerEnv for WorldEnv<'_> {
    fn create_marker(&mut self, m: &Machine) -> Marker {
        let id = entity_of(self.0, m.id).and_then(|vm| create(self.0, vm)).unwrap_or(0);
        Marker { id, ..Default::default() }
    }

    fn get_marker(&mut self, id: u64) -> Option<Marker> {
        let e = entity_of(self.0, id)?;
        let v = self.0.get::<VendMarker>(e).cloned().unwrap_or_default();
        Some(Marker { id, flags: ctx::flags(self.0, e), shop_name: v.shop_name, vm: v.vm })
    }

    fn put_marker(&mut self, mk: &Marker) {
        let Some(e) = entity_of(self.0, mk.id) else { return };
        ctx::set_local(self.0, e, BUSY, mk.flags & BUSY != 0);
        self.0.entity_mut(e).insert(VendMarker { shop_name: mk.shop_name.clone(), vm: mk.vm });
    }

    fn spawn_or_update_marker(&mut self, id: u64, created: bool) {
        let Some(e) = entity_of(self.0, id) else { return };
        if created {
            crate::lifecycle::server_init(self.0, e);
            crate::entity::network::send_network_update_immediate(self.0, e);
        } else {
            ctx::update(self.0, e);
        }
    }

    fn kill_marker(&mut self, id: u64) {
        if let Some(e) = entity_of(self.0, id) {
            crate::entity::kill::kill(self.0, e);
        }
    }
}

pub const TRY_UPDATE_POSITION: &str = "VendingMachineMapMarker.TryUpdatePosition";

/// port: VendingMachineMapMarker.TryUpdatePosition — only a machine on something else moves its marker.
#[crate::probe::hit]
pub fn try_update_position(world: &mut World, e: Entity) {
    let Some(vm) = world.get::<VendMarker>(e).and_then(|m| m.vm).and_then(|id| entity_of(world, id)) else { return };
    if crate::children::parent_of(world, vm).is_none() {
        return;
    }
    let Some(at) = crate::entity::bounds::position(world, vm) else { return };
    if let Some(mut t) = world.get_mut::<Transform>(e) {
        t.position = at.into();
    }
    crate::entity::position_net::network_position_tick(world, e);
}

/// `VendingMachine.IsLocalized`, a prefab constant.
fn is_localized(world: &World, machine: Entity) -> bool {
    ctx::prefab(world, machine).and_then(|p| p.io.as_ref()?.get("IsLocalized")?.as_bool()).unwrap_or(false)
}

/// port: VendingMachineMapMarker.Save — the shop name, the machine's id and its orders (every
/// item is allowed: `Server.Era` None).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let Some(mk) = world.get::<VendMarker>(e) else { return };
    // a marker restored from a snapshot: its token shows a pool already used
    let used = msg.vending_machine.as_ref().is_some_and(|v| v.translation_token.is_some());
    let translation_token = pooled_vending_token(world).or(used.then(String::new));
    let vm = msg.vending_machine.insert(Box::new(VendingProto { translation_token, ..Default::default() }));
    vm.shop_name = Some(mk.shop_name.clone());
    let Some(machine) = mk.vm.and_then(|id| world.resource::<NetIndex>().0.get(&crate::entity::NetId(id)).copied()) else { return };
    vm.network_id = NetworkableId(mk.vm.unwrap_or(0));
    vm.drone_accessible = ctx::has(world, machine, RESERVED3);
    if let Some(v) = world.get::<Vending>(machine) {
        if v.m.npc.is_some() && is_localized(world, machine) {
            vm.translation_token = Some(super::vending_defs::of(world, machine).translation_token);
        }
        vm.sell_order_container = Some(Box::new(VendingMachineSellOrderContainer { sell_orders: v.m.orders.iter().map(proto_order).collect() }));
    }
}
