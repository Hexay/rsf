//! `Save` / `SaveComponent` overrides of classes whose server state is their record: the message
//! starts as `Restored` (loaded, or an RPC wrote it) and each fn writes what vanilla's override writes.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{
    BaseMelee, BuildingPrivilegeRetro, BuildingPrivilegeRetroTool, Entity as ProtoEntity, FrankensteinTable, IOEntity, SimpleInt,
    SimpleUID,
};

use super::components_port::components;
use super::save::SaveInfo;
use crate::combat::state::CombatState;
use crate::deployable::ctx::{is, prefab};
use crate::loot::LootInventory;
use crate::truth::ItemDefinitions;

/// `BuildingPrivilegeRetro.Save`'s resource ids: wood, stones, metal.fragments, metal.refined.
const RETRO_RESOURCES: [i32; 4] = [-151838493, -2099697608, 69511070, 317398316];
/// Its tool slots.
const RETRO_TOOLS: std::ops::RangeInclusive<i32> = 24..=28;

type Save = fn(&World, Entity, SaveInfo, &mut ProtoEntity);

const COMPONENTS: &[(&str, Save)] = &[
    ("HittableByTrains", hittable_by_trains),
    ("SprayCanColorChangeEntityComponent", spray_can_color),
];

const CLASSES: &[(&str, Save)] = &[
    ("AssociatedSculptureStorage", crate::deployable::signs::sculpture_data::save_storage),
    ("BaseFishingRod", fishing_rod),
    ("BaseMelee", melee),
    ("BasePortal", portal),
    ("BuildingPrivilegeRetro", privilege_retro),
    ("Cassette", crate::deployable::media::cassette::save),
    ("FishMount", fish_mount),
    ("FrankensteinTable", frankenstein_table),
    ("HalloweenDungeon", halloween_dungeon),
    ("HuntingTrophy", hunting_trophy),
    ("LockOnLauncher", lock_on_launcher),
    ("PaintedItemStorageEntity", crate::deployable::signs::painted_item::save),
    ("PatternFirework", pattern_firework),
    ("PercentFullStorageContainer", crate::vehicle::engine::coaling_unload::save_percent),
    ("PhotoEntity", photo),
    ("SignContent", crate::deployable::signs::content::save),
    ("SimplePrivilege", simple_privilege),
    ("SteeringWheel", crate::deployable::steering_wheel::save),
    ("TrainCarUnloadable", crate::vehicle::engine::wagon_loot::save),
    ("WantedPoster", wanted_poster),
];

/// Whether `e`'s override makes `base.Save`'s `AutoSaveSyncVars` call inside its own `#[hit]`.
pub fn nests_base(world: &World, e: Entity) -> bool {
    is(world, e, "SimplePrivilege") || is(world, e, "BuildingPrivilegeRetro")
}

/// `BaseEntity.Save`'s component loop, unless an override nests it, then the classes' own overrides, base first.
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    if !is(world, e, "ConstructableEntity") {
        save_components(world, e, info, msg);
    }
    let chain = super::save_chain::overrides(world, e);
    let nests_portal = chain.iter().any(|c| c == "HalloweenDungeon");
    for class in chain.iter().rev().filter(|c| !(nests_portal && *c == "BasePortal")) {
        if let Some((_, f)) = CLASSES.iter().find(|(t, _)| t == class) {
            f(world, e, info, msg);
        }
    }
}

/// `BaseEntity.Save`'s `Components[i].SaveComponent(info)` loop.
pub fn save_components(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    for c in components(world, e) {
        if let Some((_, f)) = COMPONENTS.iter().find(|(t, _)| *t == c.type_name) {
            f(world, e, info, msg);
        }
    }
}

/// port: HittableByTrains.SaveComponent
#[crate::probe::hit]
fn hittable_by_trains(world: &World, e: Entity, _info: SaveInfo, msg: &mut ProtoEntity) {
    let by_train = world.get::<CombatState>(e).and_then(|s| s.last_attacker).is_some_and(|a| is(world, a, "TrainCar"));
    msg.simple_int = Some(Box::new(SimpleInt { value: by_train as i32 }));
}

/// port: SprayCanColorChangeEntityComponent.SaveComponent
#[crate::probe::hit]
fn spray_can_color(_world: &World, _e: Entity, _info: SaveInfo, msg: &mut ProtoEntity) {
    if msg.simple_uint.as_ref().is_some_and(|c| c.value == 0) {
        msg.simple_uint = None;
    }
}

/// port: BaseFishingRod.Save — `currentBobber`; a save's is dropped, as `Load` ignores it from disk.
#[crate::probe::hit]
fn fishing_rod(world: &World, e: Entity, _info: SaveInfo, msg: &mut ProtoEntity) {
    let bobber = crate::weapons::fishing::bobber_uid(world, e);
    msg.simple_uid = (bobber != 0).then(|| Box::new(SimpleUID { uid: rsf_proto::generated::global::NetworkableId(bobber) }));
}

/// port: BasePortal.Save — `targetID`, kept in the record (`spawn_group::dungeon_fresh` links a new one).
#[crate::probe::hit]
fn portal(_world: &World, _e: Entity, _info: SaveInfo, msg: &mut ProtoEntity) {
    let target = msg.io_entity.take().map_or_else(Default::default, |io| io.generic_ent_ref1);
    msg.io_entity = Some(Box::new(IOEntity { generic_ent_ref1: target, ..Default::default() }));
}

/// port: HalloweenDungeon.Save — over BasePortal's: `dungeonInstance`, `secondsUsed` and `timeAlive`, the record's.
#[crate::probe::hit]
fn halloween_dungeon(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    portal(world, e, info, msg);
    let io = msg.io_entity.get_or_insert_with(Default::default);
    if let Some(rec) = world.get::<super::saved::Restored>(e).and_then(|r| r.0.io_entity.as_deref()) {
        io.generic_ent_ref3 = rec.generic_ent_ref3;
        io.generic_float1 = rec.generic_float1;
        io.generic_float2 = rec.generic_float2;
    }
}

/// port: BaseMelee.Save — network only; both fields are the prefab's.
#[crate::probe::hit]
fn melee(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    msg.base_melee = prefab(world, e).filter(|_| !info.for_disk).map(|p| {
        Box::new(BaseMelee { can_throw_as_projectile: p.can_throw_as_projectile, only_throw_as_projectile: p.only_throw_as_projectile })
    });
}

/// port: BuildingPrivilegeRetro.Save — the four resource shares and the tool slots, to an
/// authorised viewer only.
#[crate::probe::hit]
fn privilege_retro(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    super::sync_vars::auto_save(info, msg);
    let mut out = BuildingPrivilegeRetro::default();
    let viewer = crate::base::viewer_userid(world, info.for_connection);
    let authed = !info.for_disk
        && viewer != 0
        && world.get::<crate::privilege::cupboard::Privilege>(e).is_some_and(|p| p.is_authed(viewer));
    if authed && let Some(LootInventory(inv)) = world.get::<LootInventory>(e) {
        let defs = world.resource::<ItemDefinitions>();
        out.resources = RETRO_RESOURCES
            .iter()
            .map(|&id| {
                let stackable = defs.get(id).map_or(0, |d| d.stackable) as f32;
                crate::item::take::amount(inv, defs, id, false) as f32 / ((inv.capacity - 5) as f32 * stackable)
            })
            .collect();
        let names = prefab(world, e).map_or(&[][..], |p| p.fields.base.allowed_construction_items.as_slice());
        let allowed: Vec<i32> = names.iter().filter_map(|s| defs.by_name(s)).map(|d| d.itemid).collect();
        out.tools = RETRO_TOOLS
            .map(|slot| {
                let item = inv.slot(slot).map(|i| &inv.items[i]).filter(|i| allowed.contains(&i.itemid));
                item.map_or_else(BuildingPrivilegeRetroTool::default, |i| BuildingPrivilegeRetroTool { item_id: i.itemid, skinid: i.skin })
            })
            .collect();
    }
    msg.building_privilege_retro = Some(Box::new(out));
}

/// port: FrankensteinTable.Save
#[crate::probe::hit]
fn frankenstein_table(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    msg.frankenstein_table = None;
    if info.for_disk {
        return;
    }
    let item_ids = world.get::<LootInventory>(e).map_or_else(Vec::new, |LootInventory(inv)| {
        (0..inv.capacity).filter_map(|s| inv.slot(s)).map(|i| inv.items[i].itemid).collect()
    });
    msg.frankenstein_table = Some(Box::new(FrankensteinTable { item_ids }));
}

/// port: FishMount.Save — `currentFishItemIndex` follows slot 0 (`PostServerLoad`, `OnItemAddedOrRemoved`).
#[crate::probe::hit]
fn fish_mount(world: &World, e: Entity, _info: SaveInfo, msg: &mut ProtoEntity) {
    msg.simple_int.get_or_insert_default().value = crate::deployable::signs::decor::fish_index(world, e);
}

/// port: HuntingTrophy.Save — `CurrentTrophyData` is the record's `headData`.
#[crate::probe::hit]
fn hunting_trophy(_world: &World, _e: Entity, _info: SaveInfo, _msg: &mut ProtoEntity) {}

/// port: LockOnLauncher.Save — network only. TODO(exact): `currentLockTime` (UpdateLockTarget).
#[crate::probe::hit]
fn lock_on_launcher(_world: &World, _e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    let lock = msg.io_entity.as_ref().map_or(0.0, |io| io.generic_float1);
    msg.io_entity = (!info.for_disk).then(|| Box::new(IOEntity { generic_float1: lock, ..Default::default() }));
}

fn pattern_firework(world: &World, e: Entity, _info: SaveInfo, msg: &mut ProtoEntity) {
    msg.pattern_firework = Some(Box::new(crate::deployable::small::pattern_firework::state_of(world, e)));
}

/// port: SimplePrivilege.Save — `authorizedPlayers` is the record's `users`.
#[crate::probe::hit]
fn simple_privilege(world: &World, _e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    super::sync_vars::auto_save(info, msg);
    let users = msg.building_privilege.take().map_or_else(Vec::new, |p| p.users);
    let p = msg.building_privilege.insert(Default::default());
    p.users = super::msg_pool::pooled_name_ids(world, users.iter().map(|u| u.userid));
}

/// port: PhotoEntity.Save — photographer and crc are the record's (`weapons::instant_camera`).
#[crate::probe::hit]
fn photo(_world: &World, _e: Entity, _info: SaveInfo, msg: &mut ProtoEntity) {
    msg.photo.get_or_insert_with(Default::default);
}

/// port: WantedPoster.Save — crc, id and name are the record's (`signs::signage::update_poster`).
#[crate::probe::hit]
fn wanted_poster(_world: &World, _e: Entity, _info: SaveInfo, msg: &mut ProtoEntity) {
    msg.wanted_poster.get_or_insert_with(Default::default);
}
