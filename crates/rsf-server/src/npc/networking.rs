//! `NPCNetworking` on the server (rsf-ai `networking`), on each prefab truth's components.json
//! lists it with: `InitShared` at spawn ([`server_init`]), the host half of `Tick` (the brains compute its
//! inputs after their FSM tick), and `SaveComponent`'s `npcTargetState`. The state lives in
//! `NetIndex` by net id (see `entity::NetIndex`). Vectors: data/vectors/server/npc-networking
//! (InitShared, SaveComponent), npc-networking-net (SaveComponent, non-disk); Tick needs bench brains.

use bevy_ecs::prelude::*;
use rsf_ai::networking::{FLAG_IS_ALERT, Inputs, NpcNetworking};
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, NPCTargetState};
use rsf_proto::generated::unityengine::Vector3;

use crate::entity::groups::Groups;
use crate::entity::save::SaveInfo;
use crate::entity::{NetIndex, NetworkDirty, Networkable, Transform};
use crate::math::unity;
use crate::probe::{V, inventory};
use crate::truth::Prefabs;

/// [`init_shared`] on a prefab that carries the component, once: `BaseNetworkable.Spawn` runs
/// `InitShared` before `ServerInit` and the first `SendNetworkUpdateImmediate`, so the spawn
/// (`entity::spawn::spawn_prefab_as`) and `lifecycle::server_init` (loads, other spawns) both call it.
pub fn server_init(world: &mut World, e: Entity) {
    if carries(world, e) && state(world, e).is_none() {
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

/// port: NPCNetworking.Tick — its reads through the traced SenseComponent queries, in vanilla's
/// order; `None` = no brain or no agent (vanilla's null `Senses`/`Agent`). Brain hosts, which hold
/// `&World` mid-pass, read the same through `animal::brain::networking::inputs` and call [`tick`].
#[crate::probe::hit(vector = invoke_tick)]
pub fn tick_component(world: &mut World, e: Entity) -> Option<()> {
    let eye_rotation = crate::animal::brain::get_eye_transform(world, e)?;
    let desired_swim_depth = crate::animal::brain::desired_swim_depth(world, e)?;
    let has_target = crate::animal::brain::find_target(world, e)?;
    tick(world, e, &Inputs { eye_rotation, desired_swim_depth, has_target });
    Some(())
}

fn invoke_tick(world: &mut World, v: &crate::vector::Vector) -> Result<Option<crate::vector::Json>, String> {
    let e = crate::vector::host(world, v)?;
    if !crate::animal::brain::gen2::hosts(world, e) {
        return Err(crate::animal::brain::gen2::NO_HOST.into());
    }
    tick_component(world, e).ok_or("no agent")?;
    Ok(None)
}

/// NPCNetworking.Tick's flag and send; `i` = what the brain read off its senses and agent.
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

/// port: NPCNetworking.SaveComponent — on an entity that has one (InitShared ran at its spawn).
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if let Some(state) = state(world, e) {
        save_component(state, info, msg);
    }
}

fn save_component(n: &NpcNetworking, info: SaveInfo, msg: &mut ProtoEntity) {
    if info.for_disk {
        return;
    }
    let [x, y, z] = n.look_direction;
    msg.npc_target_state = Some(Box::new(NPCTargetState { look_direction: Vector3 { x, y, z }, desired_swim_depth: n.desired_swim_depth }));
}

/// A puppet's `NPCTargetState` as vanilla's snapshot carried it: its brain's `Tick` wrote them.
pub fn pin_target_state(world: &mut World, e: Entity, look: [f32; 3], swim: f32) {
    let Some(id) = world.get::<Networkable>(e).map(|n| n.id) else { return };
    if let Some(s) = world.resource_mut::<NetIndex>().into_inner().2.get_mut(&id) {
        s.look_direction = look;
        s.desired_swim_depth = swim;
    }
}

fn state(w: &World, e: Entity) -> Option<&NpcNetworking> {
    w.resource::<NetIndex>().2.get(&w.get::<Networkable>(e)?.id)
}

fn carries(w: &World, e: Entity) -> bool {
    w.get::<Networkable>(e).is_some_and(|n| w.resource::<Prefabs>().get(n.prefab_id).is_some_and(|i| i.components.npc_networking))
}

/// Whether `e`'s prefab has its NPCNetworking at `_components.<I>` (the tap's locator).
fn at_index<const I: u32>(w: &World, e: Entity) -> bool {
    w.get::<Networkable>(e).is_some_and(|n| w.resource::<Prefabs>().get(n.prefab_id).is_some_and(|i| i.components.npc_networking_index == Some(I)))
}

/// A carrier before [`init_shared`] reads as the component's field defaults.
fn read_state<const I: u32>(w: &World, e: Entity) -> Option<NpcNetworking> {
    at_index::<I>(w, e).then(|| state(w, e).cloned().unwrap_or_default())
}

fn state_mut<const I: u32>(w: &mut World, e: Entity) -> Result<&mut NpcNetworking, String> {
    if !at_index::<I>(w, e) {
        return Err(format!("no NPCNetworking at _components.{I}"));
    }
    let id = w.get::<Networkable>(e).ok_or("no Networkable")?.id;
    Ok(w.resource_mut::<NetIndex>().into_inner().2.entry(id).or_default())
}

fn read_look<const I: u32>(w: &World, e: Entity) -> Option<V> {
    Some(V::Floats(read_state::<I>(w, e)?.look_direction.to_vec()))
}

fn set_look<const I: u32>(w: &mut World, e: Entity, v: &crate::vector::Json) -> Result<(), String> {
    let p = <rsf_physics::Vec3 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
    state_mut::<I>(w, e)?.look_direction = [p.x, p.y, p.z];
    Ok(())
}

fn read_depth<const I: u32>(w: &World, e: Entity) -> Option<V> {
    Some(V::F32(read_state::<I>(w, e)?.desired_swim_depth))
}

fn set_depth<const I: u32>(w: &mut World, e: Entity, v: &crate::vector::Json) -> Result<(), String> {
    state_mut::<I>(w, e)?.desired_swim_depth = <f32 as crate::vector::FromValue>::from_value(v).ok_or_else(|| format!("can't decode {v}"))?;
    Ok(())
}

// One registration per possible index; each reads only on prefabs whose truth index is that one.
macro_rules! component_fields {
    ($($i:literal)*) => {$(
        inventory::submit! {
            crate::watch::Field { path: concat!("_components.", $i, ".<LookDirection>k__BackingField"), read: read_look::<$i>, set: Some(set_look::<$i>) }
        }
        inventory::submit! {
            crate::watch::Field { path: concat!("_components.", $i, ".<DesiredSwimDepth>k__BackingField"), read: read_depth::<$i>, set: Some(set_depth::<$i>) }
        }
    )*};
}

component_fields!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15);
