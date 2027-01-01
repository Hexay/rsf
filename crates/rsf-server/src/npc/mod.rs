//! Player-type NPCs (`NPCPlayer`: scarecrows, scientists, tunnel dwellers, bandit guards …),
//! handled as animals are (docs/server/ANIMALS.md): no AI. A replay spawns the recording's
//! (`spawn`, rsf.pins `npcs`) as vanilla networked them and moves them as it did
//! (`animal::puppet`); what happens to them (damage, death, the corpse) is ours (`damage`).
//! See docs/server/NPCS.md.

pub mod brain;
pub mod corpse;
pub mod damage;
pub mod disk_state;
pub mod entity_zones;
pub mod equip;
pub mod greeting_pins;
pub mod ignored;
pub mod navbuild;
pub mod networking;
pub mod pins;
pub mod player_data;
pub mod poses;
pub mod scenario;
pub mod sci2;
pub mod shopkeeper;
pub mod shots;
pub mod spawn;
pub mod talking;
pub mod throws;
pub mod wake_aiz_port;
pub mod weapon;

/// `ConVar.AI.move` (default true), the one reader for every port of its vanilla readers (`rsre xref reads
/// ConVar.AI::move`): NPCSpawner.WaitingForNavMesh, BaseNavigator.SetDestination (float and speed overloads,
/// via `NavConvars`) / Think / UpdateMovement, Trans_IsNavmeshReady, BoatAI.OnTick,
/// DeepSeaManager.GenerateIslandNavMeshes, DeepSeaIsland.GenerateNavMesh.
/// TODO(exact): readers in unported code: BaseNavigator.SetBaseDestination / SetCustomDestination /
/// SetDestination(BasePath), AIInformationZone.BudgetedTick (rsf-npc zone_life, no server caller),
/// BaseNpc.TickNavigation(Water) (legacy nav), AiMountedWeaponController.UpdateLoop, BaseAIBrain.DebugMoveTo.
/// NavMeshTools.CollectSourcesAsync waits on it (legacy nav), and RustNavigation.BootstrapBuildNavMesh (`navbuild::bake`).
pub fn ai_move(world: &World) -> bool {
    crate::conn::convars::flag(world, "ai.move", true)
}

/// `ConVar.AI.think`: off, no `BaseAIBrain` thinks. Gen2 animals and scientists don't ask it.
/// TODO(exact): BeeSwarmAI.ThinkAI and BeeSwarmMaster.ThinkAI read it too (neither is ported).
pub fn ai_think(world: &World) -> bool {
    crate::conn::convars::flag(world, "ai.think", true)
}

/// This frame's clock for a `RustNavMeshAgent.Tick`, at the caller's `Time.time`.
pub fn agent_frame(world: &World, time: f32) -> rsf_ai::agent::tick::Frame {
    let t = world.resource::<crate::sim::SimTime>();
    rsf_ai::agent::tick::Frame { dt: t.delta, smooth_dt: t.smooth_delta(), time }
}

/// `ConVar.AI::npc_enable`. Off, Bootstrap.StartServer builds no monument or dungeon navmesh (Bootstrap.cs AiManager
/// block; MonumentNavMesh / DungeonNavmesh / GenerateDungeonBase check it too).
pub fn npc_enable(world: &World) -> bool {
    crate::conn::convars::flag(world, "ai.npc_enable", true)
}

use bevy_ecs::prelude::*;
use rsf_proto::Limits;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use crate::children::SpawnedBy;
use crate::combat::hurt::Combat;
use crate::entity::groups::switch_group;
use crate::entity::saved::{LimitNetworking, Restored};
use crate::entity::{NetworkDirty, Networkable};
use crate::item::Item;
use crate::item::container::Accept;
use crate::item::save::load_container;
use crate::truth::ItemDefinitions;

/// A player-type NPC the server networks (no `Player`: no connection, tick or AntiHack).
#[derive(Component, Debug, Clone, Default)]
pub struct Npc {
    /// As `Player.fall`: a loaded one sleeps until `DelayedSleepEnd`.
    pub fall: Option<crate::entity::server_fall::Fall>,
    /// `DeathIconOverride`'s prefab id.
    pub death_icon: Option<u32>,
    /// `loadoutname`; never saved. TODO(exact): unknown for a pinned NPC, whose loadout the recording drew.
    pub loadout: Option<std::sync::Arc<str>>,
}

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

/// port: BasePlayer.Save's `mortarCooldown` (what is left of a loaded NPC's, else `-GetNetworkTime`) and `UpdateModelState` on the copy, on every NPC snapshot.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, info: crate::entity::save::SaveInfo, msg: &mut ProtoEntity) {
    if !is(world, e) {
        return;
    }
    if let (Some(r), Some(b)) = (shopkeeper::network_rotation(world, e), msg.base_entity.as_mut()) {
        b.rot = r.proto();
    }
    let time = info.game_time(world);
    let dead = msg.base_combat.as_ref().is_some_and(|c| c.state == crate::entity::player::life::DEAD);
    if let Some(bp) = msg.base_player.as_mut() {
        bp.mortar_cooldown = world.get::<crate::persist::player_disk::LoadedTimers>(e).map_or(0.0, |t| t.mortar_until) - time;
        let flags = bp.player_flags;
        if let Some(ms) = bp.model_state.as_deref_mut() {
            // A recorded NPC's seat isn't always modelled: its record's bit stands in.
            let mounted = world.get::<crate::vehicle::Mounted>(e).is_some() || ms.flags & crate::entity::player::model_flags::MOUNTED != 0;
            crate::entity::save_player::update_model_state(ms, flags, dead, mounted);
        }
    }
    player_data::save(world, e, info, msg);
    shopkeeper::save(world, e, msg);
}

/// Its children (held entities), in `children` order.
pub fn children(world: &mut World, e: Entity) -> Vec<Entity> {
    if !is(world, e) {
        return Vec::new();
    }
    kids(world, e)
}

/// `e`'s children by either link, in `children` order: pinned/restored ones (`SpawnedBy`) and a
/// live loadout's (`Held.owner`: an NPC's weapons, a weapon's mods).
fn kids(world: &mut World, e: Entity) -> Vec<Entity> {
    let mut v = crate::children::children_of(world, e);
    if let Some(id) = world.get::<Networkable>(e).map(|n| n.id) {
        v.extend(crate::entity::held::children_of(world, id));
    }
    crate::children::links::in_add_order(world, e, v)
}

/// The NPC moved groups or hid: its children follow (`OnNetworkGroupChange` → the children's
/// `net.SwitchGroup`, no GroupChange: proj2-pitchsetter vanilla sends none for mp5 24092; hidden with it).
/// TODO(exact): a spawned NPC's held child shows with it, not after UpdatedVisibleHolsteredItems
/// (PlayerInventory.cs:364-376); pins lack the child's first send (net-handover § Held children).
pub fn follow(world: &mut World, e: Entity) {
    let Some(group) = world.get::<Networkable>(e).and_then(|n| n.group) else {
        return;
    };
    let hidden = world.get::<LimitNetworking>(e).is_some();
    for c in children(world, e) {
        let mut c_mut = world.entity_mut(c);
        if hidden && !c_mut.contains::<LimitNetworking>() {
            c_mut.insert((LimitNetworking, HiddenWithParent));
        } else if !hidden && c_mut.take::<HiddenWithParent>().is_some() {
            c_mut.remove::<LimitNetworking>();
        }
        if switch_group(world, c, group) {
            inherit_group(world, c, group);
        }
        place_ahead(world, c, e, group);
    }
}

/// A pinned child vanilla gathered before its parent at joins (`NpcPin::ahead`; the pin's doc
/// names vanilla's mechanism): its slot in `group` moves to just before the parent's.
#[derive(Component)]
pub(crate) struct AheadOfParent;

fn place_ahead(world: &mut World, c: Entity, parent: Entity, group: u32) {
    if world.get::<AheadOfParent>(c).is_some() {
        move_next_to(world, c, parent, group, true);
    }
}

/// Marks or unmarks `c` [`AheadOfParent`] and moves its slot to just before or after its parent's.
pub fn set_ahead(world: &mut World, c: Entity, ahead: bool) {
    if ahead {
        world.entity_mut(c).insert(AheadOfParent);
    } else {
        world.entity_mut(c).remove::<AheadOfParent>();
    }
    let parent = world.get::<SpawnedBy>(c).map(|p| p.0);
    let group = world.get::<Networkable>(c).and_then(|n| n.group);
    if let (Some(parent), Some(group)) = (parent, group) {
        move_next_to(world, c, parent, group, ahead);
    }
}

fn move_next_to(world: &mut World, c: Entity, parent: Entity, group: u32, before: bool) {
    let ids = [c, parent].map(|x| world.get::<Networkable>(x).filter(|n| n.group == Some(group)).map(|n| n.id));
    if let [Some(id), Some(anchor)] = ids {
        world.resource_mut::<crate::entity::groups::Groups>().move_next_to(group, id, anchor, before);
    }
}

/// A child limited only because its NPC hid; one limited on its own (an idle belt item,
/// `npc::spawn` idle_held) stays limited when the NPC shows again.
#[derive(Component)]
pub(crate) struct HiddenWithParent;

/// `child.net.SwitchGroup` down a held entity's own children (a weapon's mods), each level's
/// `OnNetworkGroupChange` passing it on; no `GroupChange`.
fn inherit_group(world: &mut World, e: Entity, group: u32) {
    for c in kids(world, e) {
        if switch_group(world, c, group) {
            inherit_group(world, c, group);
        }
        place_ahead(world, c, e, group);
    }
}

/// What it wears (`inventory.containerWear`): its live inventory (spawned), else its snapshot's.
pub fn wear(world: &World, e: Entity) -> Vec<Item> {
    items(world, e, crate::item::moves::WEAR)
}

/// An NPC's container `k` (`item::moves` index): its live inventory, else its saved record's.
pub fn items(world: &World, e: Entity, k: usize) -> Vec<Item> {
    if let Some(inv) = world.get::<crate::entity::inventory::PlayerInventory>(e).filter(|_| is(world, e)) {
        return inv.containers.0[k].items.clone();
    }
    let Some(inv) = world.get::<Restored>(e).filter(|_| is(world, e)).and_then(|r| r.0.base_player.as_deref()?.inventory.as_deref())
    else {
        return Vec::new();
    };
    let c = match k {
        crate::item::moves::MAIN => inv.inv_main.as_deref(),
        crate::item::moves::BELT => inv.inv_belt.as_deref(),
        _ => inv.inv_wear.as_deref(),
    };
    c.map(|c| load_container(c, world.resource::<ItemDefinitions>(), Accept::Any).items).unwrap_or_default()
}

pub fn decode(hex: &str) -> Option<ProtoEntity> {
    let bytes = crate::animal::pins::hex(hex);
    ProtoEntity::decode_exact(&bytes, Limits::NONE).ok()
}

/// A pinned later snapshot: vanilla's state (flags, model state, held item …) as its
/// `SendNetworkUpdate` (`send`; else its delivery step queues it); health and life state stay
/// ours (`damage`). A child keeps its parent.
pub fn apply_snapshot(world: &mut World, e: Entity, hex: &str, send: bool) {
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
    world.entity_mut(e).insert(Restored(msg));
    if send {
        world.entity_mut(e).insert(NetworkDirty);
    }
}
