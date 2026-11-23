//! `NPCNetworking` on the server (rsf-ai `networking`), on each prefab truth's components.json
//! lists it with: `InitShared` at server init, the host half of `Tick` (the brains compute its
//! inputs after their FSM tick), and `SaveComponent`'s `npcTargetState`. The state lives in
//! `NetIndex` by net id (see `entity::NetIndex`).

use bevy_ecs::prelude::*;
use rsf_ai::networking::{FLAG_IS_ALERT, Inputs, NpcNetworking};
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, NPCTargetState};
use rsf_proto::generated::unityengine::Vector3;

use crate::entity::groups::Groups;
use crate::entity::save::SaveInfo;
use crate::entity::{NetIndex, NetworkDirty, Networkable, Transform};
use crate::math::unity;
use crate::truth::Prefabs;

/// [`init_shared`] on a prefab that carries the component.
pub fn server_init(world: &mut World, e: Entity) {
    let Some(n) = world.get::<Networkable>(e) else { return };
    if world.resource::<Prefabs>().get(n.prefab_id).is_some_and(|i| i.components.npc_networking) {
        init_shared(world, e);
    }
}

/// port: NPCNetworking.InitShared
#[crate::probe::hit]
fn init_shared(world: &mut World, e: Entity) {
    let (Some(id), Some(r)) = (world.get::<Networkable>(e).map(|n| n.id), world.get::<Transform>(e).map(|t| t.rotation)) else { return };
    let f = unity::rotate(unity::euler(rsf_physics::v3(r.x, r.y, r.z)), unity::FORWARD);
    world.resource_mut::<NetIndex>().2.insert(id, NpcNetworking::init_shared([f.x, f.y, f.z]));
}

/// port: NPCNetworking.Tick
/// The flag and send; `i` = what the brain read off its senses and agent.
#[crate::probe::hit]
pub fn tick(world: &mut World, e: Entity, i: &Inputs) {
    let Some(n) = world.get::<Networkable>(e) else { return };
    let (id, group) = (n.id, n.group);
    let alert = crate::base::flags::has(world, e, FLAG_IS_ALERT);
    let subscribed = group.is_some_and(|g| !world.resource::<Groups>().subscribers(g).is_empty());
    let Some(state) = world.resource_mut::<NetIndex>().into_inner().2.get_mut(&id) else { return };
    let Some(flag) = state.tick(i, alert, subscribed) else { return };
    crate::base::flags::set_local(world, e, FLAG_IS_ALERT, flag);
    world.entity_mut(e).insert(NetworkDirty);
}

/// [`save_component`] on an entity that has one.
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let Some(n) = world.get::<Networkable>(e) else { return };
    if let Some(state) = world.resource::<NetIndex>().2.get(&n.id) {
        save_component(state, info, msg);
    }
}

/// port: NPCNetworking.SaveComponent
#[crate::probe::hit]
fn save_component(n: &NpcNetworking, info: SaveInfo, msg: &mut ProtoEntity) {
    if info.for_disk {
        return;
    }
    let [x, y, z] = n.look_direction;
    msg.npc_target_state = Some(Box::new(NPCTargetState { look_direction: Vector3 { x, y, z }, desired_swim_depth: n.desired_swim_depth }));
}
