//! The `Load(fromDisk)` of the M3/M4 runtime types, from a loaded record into the components a
//! runtime spawn gives them: constructions (`Placed`, `Block`, `Decay`, door/workbench; growables: `farming`),
//! held entities of a player's items, dropped items and player corpses.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use crate::building::block::{Extra, flags};
use crate::building::wallpaper::Paper;
use crate::building::{Block, BuildingDefs, BuildingManager, Decay, Placed};
use crate::combat::corpse::PlayerCorpse;
use crate::entity::held::Held;
use crate::entity::inventory::PlayerInventory;
use crate::entity::player::Player;
use crate::entity::saved::{LimitNetworking, Restored};
use crate::entity::world_item::WorldItem;
use crate::entity::{NetId, NetIndex, Networkable};
use crate::guns::magazine::Magazine;
use crate::item::ItemContainer;
use crate::item::container::Accept;
use crate::item::save::load_item;
use crate::truth::{ItemDefinitions, Prefabs};

fn prefab(world: &World, e: Entity) -> u32 {
    world.get::<Networkable>(e).map_or(0, |n| n.prefab_id)
}

/// port: ItemContainer.Load (`item::save::load_container`).
#[crate::probe::hit]
pub fn container(world: &World, p: &rsf_proto::generated::protobuf::ItemContainer, accept: Accept) -> ItemContainer {
    crate::item::save::load_container(p, world.resource::<ItemDefinitions>(), accept)
}

/// port: DecayEntity.Load (fromDisk) for a prefab the server builds:
/// owner, flags without `Reserved1`/`Reserved2` (rotate and demolish windows closed), grade and
/// model, the saved building (`AttachToBuilding` + `LoadBuildingID`), the grade's skin colliders.
/// A running server's save (`SpawnPins::live_save`) was never reloaded there: its open windows
/// stay open (their unsaved `Invoke`s are taken as outlasting the replayed window).
/// port: BuildingBlock.Load
#[crate::probe::hit]
pub fn construction(world: &mut World, e: Entity, rec: &ProtoEntity) {
    let Some(c) = world
        .get_resource::<BuildingDefs>()
        .and_then(|d| d.get(prefab(world, e)))
    else {
        return;
    };
    let be = rec.base_entity.as_deref().cloned().unwrap_or_default();
    let live = world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    let closed = if live { 0 } else { flags::DEMOLISH | flags::CAN_ROTATE };
    world.entity_mut(e).insert(Placed {
        construction: c.clone(),
        flags: be.flags & !closed,
        owner: rec.owner_info.as_ref().map_or(0, |o| o.steamid),
        skin: be.skinid,
        stop_demolishable_at: None,
        stop_rotatable_at: None,
        boat: Default::default(),
    });
    if c.is_building_block {
        let b = rec.building_block.as_deref().cloned().unwrap_or_default();
        let block = Block {
            grade: b.grade,
            skin: be.skinid,
            model_state: b.model,
            custom_colour: rec.simple_uint.as_ref().map_or(0, |s| s.value),
            paper: rec.building_block.as_deref().map_or([Paper::NONE; 2], |b| {
                [
                    Paper { id: b.wallpaper_id, health: b.wallpaper_health, rotation: b.wallpaper_rotation },
                    Paper { id: b.wallpaper_id2, health: b.wallpaper_health2, rotation: b.wallpaper_rotation2 },
                ]
            }),
        };
        world.entity_mut(e).insert(block);
    }
    let decay = world
        .resource::<Prefabs>()
        .get(c.prefab_id)
        .is_some_and(|p| p.is("DecayEntity"));
    if decay {
        let id = rec.decay_entity.as_ref().map_or(0, |d| d.building_id);
        world.entity_mut(e).insert(Decay {
            building_id: 0,
            time_placed: 0.0,
        });
        if id != 0 {
            crate::building::manager::attach_to_building(world, e, id);
            let mut m = world.resource_mut::<BuildingManager>();
            m.max_id = m.max_id.max(id);
        }
    }
    if c.door {
        world.entity_mut(e).insert(Extra::Door);
    }
    if c.entity_type == "Workbench" {
        world.entity_mut(e).insert(Extra::Workbench);
    }
}

/// port: HeldEntity.Load (`InitOwnerPlayer`) for the held entity of an item in
/// a player's inventory (owned and holstered like a runtime one), of a turret's gun, or of an
/// unparented item (in the world or a container: ClearOwnerPlayer's state, networked by a later
/// SetOwnerPlayer); its magazine as saved.
/// port: HeldEntity.PostServerLoad
#[crate::probe::hit]
pub fn held(world: &mut World, e: Entity, rec: &ProtoEntity) {
    let Some(h) = rec.held_entity.as_deref() else {
        return weapon_mod(world, e, rec);
    };
    let parent = rec.parent.as_deref();
    let owner = parent.and_then(|p| world.resource::<NetIndex>().0.get(&NetId(p.uid.0)).copied());
    let player = owner.is_some_and(|o| world.get::<Player>(o).is_some());
    // a turret's gun: `ClearOwnerPlayer`, then `UpdateAttachedWeapon` parents it back (`owner`)
    let turret = owner.is_some_and(|o| crate::deployable::ctx::is(world, o, "AutoTurret"));
    // TODO(exact): a held entity parented to anything else (racks, corpses) keeps its saved state
    if parent.is_some() && !player && !turret {
        return;
    }
    let info = world.resource::<Prefabs>().get(prefab(world, e)).cloned().unwrap_or_default();
    let flags = rec.base_entity.as_ref().map_or(0, |b| b.flags);
    crate::deployable::media::stations::load_held(world, e, rec);
    crate::deployable::media::phone::ensure(world, e);
    // an unparented one keeps its record: the disk save writes what ours doesn't model (ioEntity)
    if parent.is_some() {
        world.entity_mut(e).remove::<Restored>();
    }
    world.entity_mut(e).insert(Held {
        item_uid: h.item_uid.0,
        owner: parent.map(|p| NetId(p.uid.0)),
        bone: parent.map_or_else(|| info.hand_bone.unwrap_or(0), |p| p.bone),
        flags,
        vis: crate::entity::holster::Vis::Invis,
        holster_visible: false,
    });
    if player {
        // SetOwnerPlayer's SetParent: off the player's children and back on at the end
        crate::children::links::relink(world, e, owner, owner);
    }
    let live = world
        .get_resource::<crate::gather::pins::SpawnPins>()
        .is_some_and(|p| p.live_save);
    if live && player {
        crate::entity::holster::restore_saved_visibility(world, e);
    }
    crate::guns::magazine::server_init(world, e);
    let saved = rec
        .base_projectile
        .as_deref()
        .and_then(|p| p.primary_magazine.as_deref());
    crate::weapons::flamethrower::server_init(world, e, saved.map(|s| s.contents));
    crate::liquid::weapon::load(world, e, saved.map(|s| s.contents));
    crate::weapons::chainsaw::server_init(world, e, saved.map(|s| s.contents));
    crate::entity::shield::server_init(world, e);
    crate::deployable::electric::detonator_load(world, e, rec);
    if let (Some(s), Some(mut m)) = (saved, world.get_mut::<Magazine>(e)) {
        m.contents = s.contents;
        m.ammo_type = s.ammo_type;
        m.capacity = s.capacity;
    }
}

/// What `BaseEntity.Load` (persist::load) leaves of a `ProjectileWeaponMod`: SetParent onto the saved
/// parent's bone (its children end up in load order), the flags as saved; no `ownerItemUID` (it is no
/// HeldEntity). Its record stays for the zoom level, its parent now `Held.owner`.
fn weapon_mod(world: &mut World, e: Entity, rec: &ProtoEntity) {
    if !crate::deployable::ctx::is(world, e, "ProjectileWeaponMod") {
        return;
    }
    let parent = rec.parent.as_deref().filter(|p| p.uid.0 != 0);
    let flags = rec.base_entity.as_ref().map_or(0, |b| b.flags);
    if let Some(mut r) = world.get_mut::<Restored>(e) {
        r.0.parent = None;
    }
    world.entity_mut(e).insert(Held {
        item_uid: 0,
        owner: parent.map(|p| NetId(p.uid.0)),
        bone: parent.map_or(0, |p| p.bone),
        flags,
        vis: crate::entity::holster::Vis::Invis,
        holster_visible: false,
    });
    let owner = parent.and_then(|p| world.resource::<NetIndex>().0.get(&NetId(p.uid.0)).copied());
    crate::children::links::relink(world, e, owner, owner);
    if crate::guns::weapon_mod_port::post_server_load_limit_networking(flags & crate::base::flags::DISABLED != 0) {
        world.entity_mut(e).insert(LimitNetworking);
    } else {
        world.entity_mut(e).remove::<LimitNetworking>();
    }
}

/// port: WorldItem.Load — the item it holds; a `DroppedItem`'s `ServerInit` arms a full
/// `IdleDestroy` (the timer is not saved) and its position tick. Its rigidbody starts at rest
/// where it was saved, and vanilla's re-settles it there within millimetres, so it gets no
/// `ItemBody`: our sphere would settle a resting item to its own rest height instead (hunt-2:
/// up to 1.5 m off on terrain triggers; docs/server/METABOLISM.md § Dropped items).
#[crate::probe::hit]
pub fn world_item(world: &mut World, e: Entity, rec: &ProtoEntity) {
    let Some(p) = rec.world_item.as_ref().and_then(|w| w.item.as_deref()) else {
        return;
    };
    if let Some(item) = load_item(p, world.resource::<ItemDefinitions>()) {
        world.entity_mut(e).insert(WorldItem::new(item));
        // WorldItem.Load → InitializeItem's NpcFoodManager.Add (a boot load's: food::seed)
        crate::animal::brain::food::server_init(world, e);
        let dropped = world.resource::<Prefabs>().id_of(crate::entity::world_item::GENERIC_WORLD_PREFAB);
        if dropped.is_some_and(|d| d == prefab(world, e)) {
            crate::entity::world_item::start_despawn(world, e);
        }
        crate::item_physics::stick::load(world, e, rec.base_entity.as_ref().map_or(0, |b| b.flags));
        if world.contains_resource::<crate::physics::Physics>() {
            crate::item_physics::net_position::start(world, e);
        }
    }
}

/// port: LootableCorpse.Load (fromDisk) + BaseCorpse.ServerInit's `ResetRemovalTime` — the
/// saved containers (main, wear, belt), the dead player's name and id; the despawn clock
/// restarts; the prefab's dispenser, full (gathering is not saved).
#[crate::probe::hit]
pub fn corpse(world: &mut World, e: Entity, rec: &ProtoEntity) {
    let Some(lc) = rec.lootable_corpse.as_deref() else {
        return;
    };
    let Some(p) = lc.private_data.as_deref().filter(|p| p.container.len() == 3) else {
        return;
    };
    let cs: Vec<ItemContainer> = p
        .container
        .iter()
        .map(|c| container(world, c, Accept::Any))
        .collect();
    let Ok(containers) = <[ItemContainer; 3]>::try_from(cs) else {
        return;
    };
    world.entity_mut(e).insert(PlayerCorpse {
        containers,
        player_name: lc.player_name.clone().unwrap_or_default(),
        streamer_name: lc.streamer_name.clone().unwrap_or_default(),
        player_steam_id: lc.player_id,
        parent: NetId(rec.corpse.as_ref().map_or(0, |c| c.parent_id.0)),
    });
    crate::combat::corpse::reset_removal_time(world, e);
    crate::combat::corpse::init_dispenser(world, e, None);
}

/// port: PlayerInventory.Load — main, belt and wear as saved (a 7-slot wear grows to 8).
#[crate::probe::hit]
pub fn inventory(world: &World, p: &rsf_proto::generated::protobuf::PlayerInventory) -> Option<PlayerInventory> {
    let (main, belt, wear) = (p.inv_main.as_deref()?, p.inv_belt.as_deref()?, p.inv_wear.as_deref()?);
    let mut wear = container(world, wear, Accept::Wear);
    if wear.capacity == 7 {
        wear.capacity = 8;
    }
    Some(PlayerInventory {
        containers: crate::item::moves::Containers([
            container(world, main, Accept::Any),
            container(world, belt, Accept::Belt),
            wear,
        ]),
        active_item: 0,
        next_update: None,
        next_run: None,
        sent_frame: None,
        update_period: crate::entity::inventory::INVENTORY_UPDATE_PERIOD,
    })
}
