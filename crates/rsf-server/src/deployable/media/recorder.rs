//! A thrown cassette recorder (`DeployedRecorder`) sticks where its body first lands.

use bevy_ecs::prelude::*;
use rsf_physics::Vec3 as PVec3;

use crate::base::flags::ON;
use crate::children::bone_id::HitCollider;
use crate::deployable::ctx::{self, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::entity::Transform;
use crate::weapons::explosive::stick::{is_own_child, place_on, through_explosive};
use crate::weapons::flight::Body;

/// Whether `e`'s prefab is a `DeployedRecorder`.
pub fn is_recorder(world: &World, e: Entity) -> bool {
    world
        .get::<crate::entity::Networkable>(e)
        .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
        .is_some_and(|p| p.is("DeployedRecorder"))
}

/// port: RecorderTool.Server_TogglePlaying
/// port: DeployedRecorder.ServerTogglePlay(RPCMessage)
#[crate::probe::hit]
pub fn toggle_playing(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    // Stream.ReadByte: -1 past the end, never a throw.
    let play = rpc.read().u8().ok() == Some(1);
    ctx::set(world, rpc.target, ON, play);
    Ok(())
}

/// port: ThrownWeapon.SetUpThrownWeapon — empty but on a `RecorderTool`:
/// port: RecorderTool.SetUpThrownWeapon — the thrown entity's `OwnerID` is the thrower's; a
/// `DeployedRecorder` takes the tool item's cassette (`cachedCassette`: its item's contents) into its
/// inventory, and the tool item's ownership share (`ItemOwnership`).
#[crate::probe::hit]
pub fn set_up_thrown_weapon(world: &mut World, tool: Entity, e: Entity) {
    let prefabs = world.resource::<crate::truth::Prefabs>();
    if !world.get::<crate::entity::Networkable>(tool).and_then(|n| prefabs.get(n.prefab_id)).is_some_and(|p| p.is("RecorderTool")) {
        return;
    }
    let player = crate::entity::held::owner_player(world, tool);
    if let Some(p) = player {
        let id = crate::deployable::ctx::userid(world, p);
        crate::deployable::signs::access::set_owner(world, e, id);
    }
    if !is_recorder(world, e) {
        return;
    }
    let cached = super::cassette_player::cached_cassette(world, tool).is_some();
    if let Some(cassette) = player.filter(|_| cached).and_then(|p| take_cassette(world, p, tool)) {
        if let Some(mut inv) = world.get_mut::<crate::loot::LootInventory>(e) {
            // a one-slot inventory, empty at spawn
            let _ = inv.0.insert(cassette.clone());
        }
        crate::entity::associated::update_parent(world, &cassette, Some(e));
    }
    crate::entity::held::take_deployed_ownership(world, e, tool);
}

/// port: RecorderTool.OnCassetteRecordingEnded — without a cassette in it vanilla throws: the caller is kicked.
#[crate::probe::hit]
pub fn on_cassette_recording_ended(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let Some(tool) = crate::entity::held_port::get_item(world, rpc.target) else { return Ok(()) };
    let Some(mut cassette) = tool.contents.as_ref().and_then(|c| c.items.first()).cloned() else { return Err(rpc.err()) };
    crate::item_create::set_ownership_by(world, &mut cassette, rpc.player, "ownership.recorded");
    if let Some(mut inv) = world.get_mut::<crate::entity::inventory::PlayerInventory>(rpc.player)
        && let Some(holder) = inv.containers.0.iter_mut().find_map(|c| crate::loot::nested::holder_mut(c, cassette.uid))
        && let Some(i) = holder.find(cassette.uid)
    {
        // AddItemOwnership's MarkDirty, which an item without shares never reaches
        holder.dirty |= cassette.ownership.is_some();
        holder.items[i] = cassette;
    }
    Ok(())
}

/// The tool item's first content (`contents.itemList[0]`), out of it.
fn take_cassette(world: &mut World, player: Entity, tool: Entity) -> Option<crate::item::Item> {
    let uid = world.get::<crate::entity::held::Held>(tool)?.item_uid;
    let mut inv = world.get_mut::<crate::entity::inventory::PlayerInventory>(player)?;
    let (c, i) = inv.containers.find(uid)?;
    let contents = inv.containers.0[c].items[i].contents.as_mut()?;
    let first = contents.items.first()?.uid;
    let cassette = contents.remove(first)?;
    inv.containers.0[c].dirty = true;
    Some(cassette)
}

/// port: DeployedRecorder.OnCollision — `DoCollisionStick` with the first contact.
/// port: DeployedRecorder.DoCollisionStick
#[crate::probe::hit]
pub fn on_collision(world: &mut World, e: Entity, (point, normal, collider): (PVec3, PVec3, Option<HitCollider>), target: Option<Entity>) {
    do_stick(world, e, point, normal, target, collider);
}

/// port: DeployedRecorder.DoStick — as `TimedExplosive.DoStick` (stick::place_on), but on any
/// entity or none: motion off first, and nothing hit (terrain) still takes the contact pose and
/// `SetParent(null, closest)`. No SetJustAttacked, no stick effect.
#[crate::probe::hit]
pub fn do_stick(world: &mut World, e: Entity, position: PVec3, normal: PVec3, ent: Option<Entity>, collider: Option<HitCollider>) {
    let (target, position) = match ent {
        Some(t) => match through_explosive(world, t, position) {
            Some((t, p)) => (Some(t), p),
            None => return,
        },
        None => (None, position),
    };
    if let Some(mut b) = world.get_mut::<Body>(e) {
        b.stop();
    }
    #[cfg(feature = "physx")]
    crate::item_physics::physx::thrown::set_motion(world, e, false);
    match target {
        Some(t) if is_own_child(world, e, t) => {}
        Some(t) => place_on(world, e, position, normal, t, collider),
        None => {
            let up = crate::entity::bounds::rotation_of(world, e).rotate(PVec3::UP);
            let rotation = crate::weapons::world_object::euler_of(crate::building::geom::look_rotation(normal, up));
            world.entity_mut(e).insert(Transform { position: position.into(), rotation: rotation.into() });
            let closest = world.resource::<crate::truth::StringPool>().get("closest");
            crate::children::parenting::set_parent(world, e, None, closest, true, false);
        }
    }
}
