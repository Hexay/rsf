//! Player-type NPCs (`NPCPlayer`: scarecrows, scientists, tunnel dwellers, bandit guards …),
//! handled as animals are (docs/server/ANIMALS.md): no AI. A replay spawns the recording's
//! (`spawn`, rsf.pins `npcs`) as vanilla networked them and moves them as it did
//! (`animal::puppet`); what happens to them (damage, death, the corpse) is ours (`damage`).
//! See docs/server/NPCS.md.

pub mod brain;
pub mod corpse;
pub mod damage;
pub mod entity_zones;
pub mod equip;
pub mod navbuild;
pub mod pins;
pub mod poses;
pub mod scenario;
pub mod sci2;
pub mod shots;
pub mod spawn;
pub mod throws;
pub mod weapon;

use bevy_ecs::prelude::*;
use rsf_proto::Limits;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use crate::children::SpawnedBy;
use crate::combat::hurt::Combat;
use crate::entity::groups::switch_group;
use crate::entity::network::send_network_group_change;
use crate::entity::saved::{LimitNetworking, Restored};
use crate::entity::{NetworkDirty, Networkable};
use crate::item::Item;
use crate::item::container::Accept;
use crate::item::save::load_container;
use crate::truth::ItemDefinitions;

/// A player-type NPC the server networks (no `Player`: no connection, tick or AntiHack).
#[derive(Component, Debug, Clone, Copy)]
pub struct Npc;

pub fn is(world: &World, e: Entity) -> bool {
    world.get::<Npc>(e).is_some()
}

/// A `ScarecrowNPC` (`AiStatistics.FamilyEnum.Murderer`).
pub fn is_scarecrow(world: &World, e: Entity) -> bool {
    is(world, e)
        && world
            .get::<Networkable>(e)
            .and_then(|n| world.resource::<crate::truth::Prefabs>().get(n.prefab_id))
            .is_some_and(|p| p.is("ScarecrowNPC"))
}

/// A saved NPC restored from the `.sav` (`entity::saved`); AI NPCs are never saved.
pub fn restorable(info: &crate::truth::PrefabInfo) -> bool {
    info.is("NPCPlayer")
}

/// port: BasePlayer.Save's `mortarCooldown` (`-GetNetworkTime` for a player that never fired a
/// mortar), on every NPC snapshot.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, time: f32, msg: &mut ProtoEntity) {
    if let Some(bp) = msg.base_player.as_mut().filter(|_| is(world, e)) {
        bp.mortar_cooldown = -time;
    }
}

/// Its children (held entities), in net id order.
pub fn children(world: &mut World, e: Entity) -> Vec<Entity> {
    if !is(world, e) {
        return Vec::new();
    }
    crate::children::children_of(world, e)
}

/// The NPC moved groups or hid: its children follow (`OnNetworkGroupChange` → the children's
/// `UpdateNetworkGroup`, the parent's group; hidden with it).
pub fn follow(world: &mut World, e: Entity) {
    let Some(group) = world.get::<Networkable>(e).and_then(|n| n.group) else {
        return;
    };
    let hidden = world.get::<LimitNetworking>(e).is_some();
    for c in children(world, e) {
        if hidden {
            world.entity_mut(c).insert(LimitNetworking);
        } else if world.get::<crate::entity::held::Held>(c).is_none() {
            // an idle belt item (npc::spawn idle_held) stays limited
            world.entity_mut(c).remove::<LimitNetworking>();
        }
        if switch_group(world, c, group) {
            if !hidden {
                send_network_group_change(world, c);
            }
            inherit_group(world, c, group);
        }
    }
}

/// `child.net.SwitchGroup` down a held entity's own children (a weapon's mods), each level's
/// `OnNetworkGroupChange` passing it on; no `GroupChange`.
fn inherit_group(world: &mut World, e: Entity, group: u32) {
    for c in crate::children::children_of(world, e) {
        if switch_group(world, c, group) {
            inherit_group(world, c, group);
        }
    }
}

/// What it wears (`inventory.containerWear`): its live inventory (spawned), else its snapshot's.
pub fn wear(world: &World, e: Entity) -> Vec<Item> {
    if let Some(inv) = world.get::<crate::entity::inventory::PlayerInventory>(e).filter(|_| is(world, e)) {
        return inv.containers.0[crate::item::moves::WEAR].items.clone();
    }
    let Some(c) = world
        .get::<Restored>(e)
        .filter(|_| is(world, e))
        .and_then(|r| r.0.base_player.as_deref()?.inventory.as_deref()?.inv_wear.as_deref())
    else {
        return Vec::new();
    };
    load_container(c, world.resource::<ItemDefinitions>(), Accept::Any).items
}

pub fn decode(hex: &str) -> Option<ProtoEntity> {
    let bytes = crate::animal::pins::hex(hex);
    ProtoEntity::decode_exact(&bytes, Limits::NONE).ok()
}

/// A pinned later snapshot: vanilla's state (flags, model state, held item …) as its
/// `SendNetworkUpdate`; health and life state stay ours (`damage`). A child keeps its parent.
pub fn apply_snapshot(world: &mut World, e: Entity, hex: &str) {
    let Some(mut msg) = decode(hex) else {
        return;
    };
    if let (Some(c), Some(bc)) = (world.get::<Combat>(e), msg.base_combat.as_mut()) {
        bc.health = c.health;
        bc.state = i32::from(c.dead);
    }
    if world.get::<SpawnedBy>(e).is_none() {
        msg.parent = None;
    }
    world.entity_mut(e).insert((Restored(msg), NetworkDirty));
}
