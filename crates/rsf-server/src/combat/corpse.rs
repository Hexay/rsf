//! `PlayerCorpse`: `BasePlayer.CreateCorpse` → `BaseEntity.DropCorpse` →
//! `PlayerCorpse.ServerInitCorpse`, `LootableCorpse.TakeFrom` (the dead player's main, wear and
//! belt move into three new containers), its network form and `RemoveCorpse` after
//! `server.corpsedespawn`, and the backpack its items drop into then (`DropItems`). Looting:
//! `corpse_loot`. Its rigidbody falls and rests as an `item_physics` sphere.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{
    Corpse, Entity as ProtoEntity, LootableCorpse as ProtoLootable, StorageBox,
};

use super::convars;
use crate::entity::bounds::center_point;
use crate::entity::inventory::PlayerInventory;
use crate::entity::invoke::Invoke;
use crate::entity::player::Player;
use crate::entity::{NetId, NetIds, Networkable, held_parent};
use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::item::save::save_container;
use crate::truth::Prefabs;

const CORPSE: &str = "assets/prefabs/player/player_corpse.prefab";

/// `LootableCorpse` state: a player's or NPC's corpse, or an animal's (`animal::lootable_corpse`).
#[derive(Component, Debug, Clone)]
pub struct PlayerCorpse {
    /// `containers`: a player's and an NPC's are main, wear, belt; an animal's has one.
    pub containers: Vec<ItemContainer>,
    pub player_name: String,
    /// `RandomUsernames.Get(userID)` for a player's, "" for an NPC's.
    pub streamer_name: String,
    pub player_steam_id: u64,
    /// `parentEnt`: the player it came from.
    pub parent: NetId,
}

/// port: LootableCorpse.SetUpContainerFromSource — a fresh container of the source's capacity
/// and volume; each item `MoveToContainer`'d (onto a stack, else the first free slot).
#[crate::probe::hit]
pub(crate) fn take_container(world: &mut World, source: &ItemContainer) -> ItemContainer {
    let uid = world.resource_mut::<NetIds>().take().0;
    let mut c =
        ItemContainer::server_initialize(uid, source.capacity, 0, source.volume, Accept::Any);
    for item in &source.items {
        crate::item::container_log::note(source.uid, item, false);
        let mut item = item.clone();
        held_parent::on_left_player(world, &mut item);
        crate::loot::move_to(world, &mut c, item);
    }
    // the move gave a removed item a slot; it stays removed
    for item in &mut c.items {
        if source.items.iter().any(|s| s.uid == item.uid && !s.is_valid()) {
            item.set_removed();
        }
    }
    c
}

/// Whether the player's corpse `Spawn` throws (its `UpdateNetworkGroup` at the player's centre).
pub fn spawn_throws(world: &World, player: Entity) -> bool {
    convars::CORPSES && crate::entity::player::network_group_throws(world, center_point(world, player).into())
}

/// port: BasePlayer.CreateCorpse (`physics.serversideragdolls` off: player_corpse.prefab) — at
/// the player's centre, `eyes.bodyRotation`, `Reserved5` = the player's DisplaySash
/// (`entity::sash`); the corpse takes main, wear and belt, then spawns; `OnKilled` pushes it
/// (`velocity::corpse_push`). Where `spawn_throws`: the id is taken, the items are gone and
/// nothing is created or sent.
#[crate::probe::port(this = player)]
pub fn create(world: &mut World, player: Entity, _flags_on_death: i32, info: Option<&super::hit::HitInfo>) -> Option<Entity> {
    if !convars::CORPSES {
        return None;
    }
    let prefab = world.resource::<Prefabs>().id_of(CORPSE)?;
    crate::entity::body_facing::apply_recorded(world, player);
    let (name, steam, body, sash) = world
        .get::<Player>(player)
        .map(|p| (p.name.clone(), p.userid, p.body_rotation, p.has(crate::entity::sash::DISPLAY_SASH)))?;
    // port: PlayerCorpse.ServerInitCorpse (not a ragdoll) — `eyes.bodyRotation`, kept exact.
    let stored = crate::entity::bounds::StoredRotation::new(body);
    let view = stored.euler;
    let parent = world.get::<Networkable>(player)?.id;
    let seconds_alive = world.get::<Player>(player).and_then(|p| p.life_story.as_ref().map(|s| s.seconds_alive));
    let inv = world.get::<PlayerInventory>(player)?.containers.0.clone();
    let [main, belt, wear] = &inv;
    let containers = vec![
        take_container(world, main),
        take_container(world, wear),
        take_container(world, belt),
    ];
    let undressed = !wear.items.is_empty();
    if let Some(mut inv) = world.get_mut::<PlayerInventory>(player) {
        for c in &mut inv.containers.0 {
            if !c.items.is_empty() {
                c.items.clear();
                c.dirty = true;
            }
        }
        inv.active_item = 0;
    }
    if undressed {
        crate::entity::player_inv_events::on_clothing_changed(world, player);
    }
    let at: crate::math::Vec3 = center_point(world, player).into();
    if spawn_throws(world, player) {
        world.resource_mut::<NetIds>().take();
        return None;
    }
    let e = crate::entity::spawn::create_prefab(
        world,
        prefab,
        at,
        view,
        crate::math::Vec3::new(1.0, 1.0, 1.0),
    )?;
    let streamer_name = world
        .get_resource::<crate::truth::usernames::RandomUsernames>()
        .map_or("", |u| u.get(steam))
        .to_owned();
    world.entity_mut(e).insert(stored);
    world.entity_mut(e).insert(PlayerCorpse {
        containers,
        player_name: name,
        streamer_name,
        player_steam_id: steam,
        parent,
    });
    crate::item::removes::follow_to_corpse(world, player, e);
    crate::lifecycle::server_init(world, e);
    if sash && let Some(mut r) = world.get_mut::<crate::entity::saved::Restored>(e) {
        r.0.base_entity.get_or_insert_with(Default::default).flags |= crate::base::flags::RESERVED5;
    }
    crate::entity::network::send_network_update_immediate(world, e);
    reset_removal_time(world, e);
    let fat = 2.0 + seconds_alive.map_or(0.0, |s| (s / 180.0).floor().clamp(0.0, 20.0));
    init_dispenser(world, e, Some(("fat.animal", fat)));
    crate::plugins::device_hooks::pair(world, rsf_plugins::Hook::OnPlayerCorpseSpawned, player, e);
    let launch = crate::item_physics::velocity::corpse_launch(world);
    if let Some(dv) = crate::item_physics::velocity::corpse_push(info) {
        world.entity_mut(e).insert(crate::item_physics::VelocityChange(dv));
    }
    crate::item_physics::settle(world, e, launch, BODY, POSITION_TICK_RATE);
    Some(e)
}

/// port: BaseCorpse.ServerInit's `resourceDispenser` (the prefab's, a player's `HumanBody` one)
/// with `extra` appended (`BasePlayer.CreateCorpse`'s fat), initialised as its `Start` does.
#[crate::probe::hit]
pub fn init_dispenser(world: &mut World, e: Entity, extra: Option<(&str, f32)>) {
    let Some(prefab) = world.get::<Networkable>(e).map(|n| n.prefab_id) else { return };
    let Some(mut info) = world.resource::<Prefabs>().get(prefab).and_then(|p| p.components.dispenser.clone()) else {
        return;
    };
    info.contained.extend(extra.map(|(name, n)| (name.to_owned(), n)));
    if let Some(d) = crate::gather::dispenser::Dispenser::new(&info, world.resource::<crate::truth::ItemDefinitions>()) {
        world.entity_mut(e).insert(d);
    }
}

/// `BaseCorpse.SetupRigidBody`'s box (the ragdoll's primary box × 2, not in the truth dump) as a
/// sphere resting where hunt-3's corpses rest [measured], `linearDamping` 0.5. Its launch is the
/// mean of `Vector3Ex.Range(-1, 1) + up` (unrecorded draws, left out), without the spin.
const BODY: crate::item_physics::Shape = crate::item_physics::Shape { radius: 0.14, offset: 0.0, drag: 0.5 };
/// `PlayerCorpse.PositionTickRate`.
const POSITION_TICK_RATE: f32 = 0.05;

/// port: BaseCorpse.ResetRemovalTime() — after `GetRemovalTime()`: `server.corpsedespawn`,
/// an NPC's `server.npccorpsedespawn`.
#[crate::probe::hit]
pub fn reset_removal_time(world: &mut World, e: Entity) {
    let npc = crate::npc::corpse::is_npc_corpse(world, e);
    reset_removal_time_for(world, e, if npc { crate::npc::corpse::NPC_CORPSE_DESPAWN } else { convars::CORPSE_DESPAWN });
}

/// port: BaseCorpse.ResetRemovalTime(Single) — `RemoveCorpse` in `dur` (a pending one cancelled).
#[crate::probe::hit]
pub fn reset_removal_time_for(world: &mut World, e: Entity, dur: f32) {
    crate::entity::invoke_lockstep::invoke(world, e, Invoke::RemoveCorpse, dur);
}

/// port: BaseCorpse.RemoveCorpse — `CanRemove` (LootableCorpse: not open) kills, else the timer
/// starts again.
#[crate::probe::hit]
pub fn remove_corpse(world: &mut World, e: Entity) {
    let open = world.get::<PlayerCorpse>(e).is_some() && crate::base::flags::get(world, e) & crate::base::flags::OPEN != 0;
    if open {
        reset_removal_time(world, e);
    } else {
        crate::entity::kill::kill(world, e);
    }
}

/// port: LootableCorpse.DoServerDestroy → DropItems (`Kill`, after `RemoveCorpse`) — what the
/// corpse still holds goes into an `item_drop_backpack` at its position, identity rotation, with
/// the dead player's name and id (`ItemContainer.Drop`: none when empty).
#[crate::probe::hit]
pub fn drop_items(world: &mut World, e: Entity) {
    let Some(mut c) = world.get::<PlayerCorpse>(e).cloned() else {
        return;
    };
    // NPCPlayerCorpse.PreDropItems: an NPC's clothes stay on it.
    if crate::npc::corpse::is_npc_corpse(world, e)
        && let Some(wear) = c.containers.get_mut(1)
    {
        wear.items.clear();
    }
    let pos = world.get::<crate::entity::Transform>(e).map_or(crate::math::Vec3::ZERO, |t| t.position);
    let owner = super::drop_container::DroppedItemContainer {
        player_name: Some(c.player_name),
        player_steam_id: c.player_steam_id,
    };
    let at = (pos, crate::math::Vec3::ZERO);
    super::drop_container::drop_as(world, super::drop_container::ITEM_DROP_BACKPACK, c.containers, at, owner);
}

/// port: PlayerCorpse.Save (network): `corpse.parentID`,
/// `lootableCorpse {playerName, playerID, streamerName, underwearSkin}`, and the wear container
/// as `storageBox.contents` (the clothes the client puts on it).
/// port: LootableCorpse.Save
/// port: BaseCorpse.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    if let Some(c) = world.get::<PlayerCorpse>(e) {
        msg.corpse = Some(Box::new(Corpse { parent_id: NetworkableId(c.parent.0) }));
    }
    if let Some(c) = msg.corpse.as_mut()
        && !world.resource::<crate::entity::NetIndex>().0.contains_key(&NetId(c.parent_id.0))
    {
        // BaseCorpse.Save: `parentID` only while `parentEnt.IsValid()` (a dead player who left, a
        // killed animal: gone).
        c.parent_id = NetworkableId(0);
    }
    let Some(c) = world.get::<PlayerCorpse>(e) else {
        return;
    };
    let clothed = world.get::<Networkable>(e).and_then(|n| world.resource::<Prefabs>().get(n.prefab_id)).is_some_and(|p| p.is("PlayerCorpse"));
    msg.lootable_corpse = Some(Box::new(ProtoLootable {
        player_name: Some(c.player_name.clone()),
        player_id: c.player_steam_id,
        streamer_name: clothed.then(|| c.streamer_name.clone()),
        ..Default::default()
    }));
    if let Some(wear) = c.containers.get(1).filter(|_| clothed) {
        msg.storage_box = Some(Box::new(StorageBox { contents: Some(Box::new(save_container(wear))) }));
    }
}
