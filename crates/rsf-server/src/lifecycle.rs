//! `BaseEntity.ServerInit` of the simulated gameplay types, for entities restored from the save
//! and those the server spawns: resource dispensers, combat health, loot inventories.

use bevy_ecs::prelude::*;

use crate::entity::Networkable;
use crate::entity::groups::Groups;

/// port: BaseEntity.ServerInit (the overrides M2 simulates); a loading record's simulated state
/// first (`persist::load`).
#[crate::probe::hit]
pub fn server_init(world: &mut World, e: Entity) {
    if let Some(mut g) = world.get_resource_mut::<Groups>() {
        g.begin_server_init(e);
    }
    overrides(world, e);
    if let Some(mut g) = world.get_resource_mut::<Groups>() {
        g.end_server_init();
    }
}

fn overrides(world: &mut World, e: Entity) {
    crate::persist::load::load_record(world, e);
    crate::persist::save_list::note_could_save(world, e);
    // Awake, before every ServerInit invoke
    crate::item_physics::buoyant::awake(world, e);
    crate::populate::apply_spawned_scale(world, e);
    crate::privilege::decay::draw_variance(world, e);
    crate::gather::resource::server_init(world, e);
    crate::combat::hurt::server_init(world, e);
    crate::animal::corpse::server_init(world, e);
    crate::parent::contacts::server_init(world, e);
    crate::item_physics::velocity::loaded_corpse(world, e);
    crate::animal::brain::food::server_init(world, e);
    crate::animal::swimming::server_init(world, e);
    crate::animal::shark::server_init(world, e);
    crate::animal::chicken::server_init(world, e);
    crate::dive_buoy::server_init(world, e);
    crate::npc::networking::server_init(world, e);
    crate::livestock::init::server_init(world, e);
    crate::combat::drop_container::server_init(world, e);
    crate::entity::tree_spawn::on_tree_spawned(world, e);
    crate::loot::server_init(world, e);
    crate::loot::hackable::server_init(world, e);
    crate::loot::freeable::server_init(world, e);
    crate::loot::container_io::server_init(world, e);
    crate::events::server_init(world, e);
    crate::stability::server_init(world, e);
    crate::privilege::server_init(world, e);
    crate::base::server_init(world, e);
    crate::entity::cast_noclip::server_init(world, e);
    crate::vehicle::server_init(world, e);
    crate::entity::invoke_fixed::server_init(world, e);
    crate::deployable::server_init(world, e);
    crate::io::spawn::server_init(world, e);
    crate::deployable::car_lift::server_init(world, e);
    crate::loot::fridge::server_init(world, e);
    crate::entity::init_flags::server_init(world, e);
    crate::io::industrial::server_init(world, e);
    crate::io::grid_queue::server_init(world, e);
    crate::autoturret::server_init(world, e);
    crate::deep_sea::server_init(world, e);
    crate::deep_sea_load::server_init(world, e);
    crate::radiation_sphere::server_init(world, e);
    crate::monument_blocker::server_init(world, e);
    crate::guns::mods_changed::invoke_delayed_mod_setup(world, e);
    crate::notify::contacts::server_init(world, e);
    crate::metal_detector_source::server_init(world, e);
    crate::metabolism::env_sync::server_init(world, e);
    crate::spawn_group::dungeon_fresh::init(world, e);
    crate::weapons::fire_pins::server_init_loaded(world, e);
    crate::weapons::explosive::stick::server_init_loaded(world, e);
    // port: BuildingBlock.ServerInit's UpdateSkin (a restored block's Load(fromDisk) one too): the
    // links exist by now, unlinked while a save loads, as vanilla's are.
    crate::building::skin::update_skin(world, e, false);
    crate::building::manager::server_init(world, e);
    crate::npc::navbuild::flush(world);
    // last: its ServerInitPostNetworkGroupAssign spawn hit check can blow it up
    crate::weapons::server_projectile::server_init_spawned(world, e);
}

/// `Spawn` overrides that run after `base.Spawn()` (ServerInit, then the first network update):
/// ItemPickup's item, which vanilla's first snapshot of a pickup lacks.
pub fn spawned(world: &mut World, e: Entity) {
    crate::entity::world_item::spawn_pickup(world, e);
}

/// Every restored entity, in net id order (an inline boot: SaveRestore.Load's, `spawn_takes::Loop::sort`)
/// so RNG draws replay, under `isLoadingSave`; then the
/// post-load entity links, stability supports and conditional models (Bootstrap after SaveRestore.Load).
pub fn init_restored(world: &mut World) {
    world.insert_resource(crate::stability::LoadingSave);
    let mut es: Vec<(u64, Entity)> = world
        .query::<(Entity, &Networkable)>()
        .iter(world)
        .map(|(e, n)| (n.id.0, e))
        .collect();
    es.sort_unstable();
    crate::entity::bot_ids::reserve_loaded(world, &[]);
    // SaveRestore.Load's per-record Spawn (ServerInit's takes and children) then Load (item uids)
    let inline = crate::children::restored::inline_boot(world).then(|| crate::persist::spawn_takes::Loop::open(world));
    if let Some(takes) = &inline {
        takes.sort(&mut es);
        crate::entity::group_order::open_boot(world, &es);
    }
    world.insert_resource(crate::deep_sea_nav::DefaultNavBuilding);
    // SaveRestore.Load creates every record before the first Spawn
    for &(_, e) in &es {
        crate::npc::entity_zones::on_enable(world, e);
    }
    for &(id, e) in &es {
        if let Some(takes) = &inline {
            takes.spawn(world, id);
        }
        crate::children::links::spawned_first(world, e, |world| {
            let init = |world: &mut World| {
                crate::npc::entity_zones::init_shared(world, e);
                server_init(world, e);
                crate::spawn_group::restored_dwelling(world, e);
            };
            if inline.is_none() {
                return init(world);
            }
            crate::entity::group_order::boot_spawn(world, e, |world| {
                init(world);
                crate::children::restored::server_init_children(world, e);
            });
        });
        if let Some(takes) = &inline {
            takes.load(world, id);
            crate::base::bag::loaded(world, e);
        }
        crate::npc::spawn::restored_start_health(world, e);
        crate::spawn_group::npc_restored_server_init(world, e);
        // SaveRestore.Load's `Load(fromDisk)` after Spawn: its StartSleeping
        crate::entity::scheduled_death::loaded_sleeper(world, e);
        // SaveRestore.Load's `Spawn()`: after ServerInit
        crate::entity::components_port::broadcast_on_parent_spawning(world, e);
    }
    world.remove_resource::<crate::deep_sea_nav::DefaultNavBuilding>();
    crate::deployable::signs::loading::load_files(world, &es);
    crate::deployable::media::cassette::load_all(world, &es);
    crate::persist::load::post_load(world);
    // SaveRestore.Load's per-record UpdateNetworkGroup (before each PostServerLoad); a live snapshot keeps its saved groups.
    if !world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save) {
        for &(_, e) in &es {
            if world.get_entity(e).is_ok() {
                crate::entity::regroup::update_world_entity_group(world, e);
            }
        }
    }
    crate::io::spawn::post_server_load(world);
    crate::loot::fridge_disk::post_server_load_all(world);
    crate::vehicle::balloon_equip::post_server_load(world);
    crate::vehicle::vine::post_server_load(world);
    crate::io::splash_targets::post_server_load(world);
    crate::deployable::electric::torch_holder::post_server_load(world);
    crate::deployable::games::card_host::post_server_load(world);
    crate::vehicle::siege_explosive::post_server_load(world);
    crate::weapons::explosive::stick::post_server_load(world);
    crate::events::excavator_signal::post_server_load(world);
    crate::spawn_group::dungeon_cells::post_server_load(world);
    crate::deployable::elevator::static_load::post_server_load(world);
    crate::deep_sea_load::post_server_load(world);
    crate::spawn_group::boat_ai::load::post_server_load(world);
    crate::deployable::small::legacy_shelter::post_server_load(world);
    world.remove_resource::<crate::stability::LoadingSave>();
    crate::stability::init_restored(world, None);
    crate::building::skin::init_restored_conditionals(world, None);
    crate::parent::boat_triggers::restore(world);
    // gotcha: after the per-record UpdateNetworkGroup above, which clears isCallingUpdateNetworkGroup
    for &(_, e) in &es {
        crate::entity::position_net::loaded_npc_first_tick(world, e);
    }
}
