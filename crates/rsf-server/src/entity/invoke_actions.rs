//! What lockstep's `InvokeHandler` runs per invoke (`invoke_tick::do_tick`): ours' port. A method
//! without one is listed in [`CADENCE_ONLY`] or is a bug: the handler warns once per name, and
//! `unit::invoke_actions` fails on any name the sources schedule.

use bevy_ecs::prelude::*;

use super::invoke_handler::{InvokeAction, cancel_invoke};

/// The scheduled methods that run nothing here, each with the reason.
pub const CADENCE_ONLY: &[(&str, &str)] = &[
    ("Bike.UpdateClients", "run by vehicle::update"),
    ("ModularCar.UpdateClients", "run by vehicle::update"),
    ("BasePlayer.UpdateClanLastSeen", "run by clans::player"),
    ("DynamicNavMesh.FinishBuildingNavmesh", "lands Unity's navmesh build, nothing else"),
    ("BasePlayer.StatSave", "writes Steam's player stats, nothing else"),
    ("MissionPoint.DropToGround", "run by notify::mission_positions as it loads the points"),
    ("NPCPlayer.TickMovement", "moves nobody: no class overrides IsNavRunning, a mounted NPC is set to where it is"),
    ("RadiationSphere.UpdateRadiation", "nothing to set: its trigger is inactive in the prefab and RadiationLights empty (radiation_sphere)"),
];

/// Runs `a`'s body; false: its method has no action here.
pub(super) fn run(world: &mut World, a: InvokeAction) -> bool {
    if a.key.method == crate::npc::brain::CLEAR_USED {
        crate::npc::brain::clear_used(world, a.key.sender);
        return true;
    }
    let Some(e) = a.key.sender.entity() else { return false };
    if crate::spawn_group::run(world, a.key.method, e) || crate::events::cargo::run_method(world, e, a.key.method) || crate::events::ch47::run_method(world, e, a.key.method)
        || crate::events::bradley::run_method(world, e, a.key.method)
        || crate::events::f15::run_method(world, e, a.key.method)
        || crate::events::lockstep::run_method(world, e, a.key.method)
        || crate::farming::run_method(world, e, a.key.method)
        || crate::weapons::fireball::run_method(world, e, a.key.method)
        || crate::deployable::run_method(world, e, a.key.method)
        || crate::notify::contacts::run_method(world, a.key.method)
        || crate::events::schedule::run_method(world, e, a.key.method)
        || crate::item_physics::buoyant::run_method(world, e, a.key.method)
        || crate::deployable::sam::run_invoke(world, e, a.key.method)
        || crate::autoturret::run_invoke(world, e, a.key.method)
        || crate::vehicle::decay::run_method(world, e, a.key.method)
        || crate::vehicle::player_boat_aboard::run_method(world, e, a.key.method)
        || crate::base::door_wounded::run_method(world, e, a.key.method)
        || crate::base::gesture_door::run_method(world, e, a.key.method)
        || crate::guns::compound_bow::run_method(world, e, a.key.method)
        || crate::notify::gesture::run_method(world, e, a.key.method)
        || crate::vehicle::vine::run_method(world, e, a.key.method)
        || crate::vehicle::zipline::run_method(world, e, a.key.method)
    {
        return true;
    }
    match a.key.method {
        "ItemBasedFlowRestrictor.TickPassthroughItemDecay" => crate::io::fuse::tick_decay(world, e),
        rsf_io::gearbox::DESTROY_ITEM => crate::io::fuse::lockstep_tick_destroy(world, e),
        crate::io::grid::SERVER_TICK => crate::io::grid::server_tick(world),
        crate::metabolism::rain_grace::CHECK => crate::metabolism::rain_grace::check_invoke(world, e),
        crate::io::grid::DETERIORATION_TICK => crate::io::grid_decay::deterioration_tick(world),
        crate::deep_sea::SERVER_TICK => crate::deep_sea::server_tick(world, e),
        crate::deep_sea_terrain::APPLY => crate::deep_sea_terrain::apply(world, e),
        crate::deployable::excavator::arm::PRODUCE => crate::deployable::excavator::arm::produce_resources(world, e),
        crate::guns::mods_changed::SETUP => crate::guns::mods_changed::delayed_mod_setup(world, e),
        crate::guns::mods_changed::CHANGED => crate::guns::mods_changed::delayed_mods_changed(world, e),
        "NPCShopKeeper.DelayedSleepEnd" => npc_end_sleeping(world, e),
        crate::npc::shopkeeper::GREETING => {
            crate::npc::shopkeeper::greeting(world, e);
        }
        crate::animal::chicken::QUEUE_CHECK => crate::animal::chicken::check_egg_drop(world, e),
        crate::animal::shark::CHECK_SLEEP_STATE => crate::animal::shark::check_sleep_state(world, e),
        crate::monument_blocker::DECAY_TICK => crate::monument_blocker::decay_tick(world, e),
        crate::spawn_group::boat_ai::night::CHECK => crate::spawn_group::boat_ai::night::night_check(world, e),
        crate::deployable::boat_station::CHECK_AUTO_CLOSE => crate::deployable::boat_station_blockers::check_auto_close(world, e),
        crate::deployable::display::vending_marker::TRY_UPDATE_POSITION => crate::deployable::display::vending_marker::try_update_position(world, e),
        crate::dive_buoy::CHECK => crate::dive_buoy::check_for_nearby_players(world, e),
        crate::dive_buoy::UPDATE => crate::dive_buoy::update_movement(world, e),
        crate::npc::poses::NPT => super::position_net::network_position_tick(world, e),
        super::position_net::UPDATE_NETWORK_GROUP => super::regroup::run_handler_invoke(world, e),
        super::global::SEND_GLOBAL_NETWORK_UPDATE => {}
        "PatrolHelicopterAI.UpdateWind" => crate::events::heli::update_wind(world, e),
        crate::metabolism::env_sync::UPDATE_NETWORK => crate::metabolism::env_sync::update_network(world, e),
        crate::vehicle::crane_params::UPDATE_PARAMS => crate::vehicle::crane_params::update_params(world, e),
        crate::deployable::electric::candle::BURN => crate::deployable::electric::candle::burn(world, e),
        crate::vehicle::engine::train::HAZARDS => crate::vehicle::engine::train::check_for_hazards(world, e),
        crate::vehicle::engine::train_barricade::DESTROY_THIS_BARRIER => crate::vehicle::engine::train_barricade::destroy_this_barrier(world, e),
        crate::vehicle::engine::train_barricade::PUSH_FORCE_TICK => crate::vehicle::engine::train_barricade::push_force_tick(world, e),
        crate::vehicle::engine::train_damage::RESET_ENGINE_TO_NORMAL => crate::vehicle::engine::train_damage::reset_engine_to_normal(world, e),
        crate::vehicle::engine::rhib_release::CENTRE_BACK => crate::vehicle::engine::rhib_release::centre_back(world, e),
        crate::vehicle::engine::train_signal::REFRESH => crate::vehicle::engine::train_signal::refresh_light_state(world, e),
        crate::vehicle::update::HELI_UPDATE | crate::vehicle::update::SUB_UPDATE | crate::vehicle::engine::horse::UPDATE | crate::vehicle::engine::train_car::UPDATE_CLIENTS => crate::vehicle::update::lockstep_update_invoke(world, e),
        crate::vehicle::dpv::UPDATE => crate::vehicle::dpv::send_client_update(world, e),
        crate::vehicle::engine::turret::REFRESH => crate::vehicle::engine::turret::refresh_gun_state(world, e),
        crate::vehicle::engine::turret::ATTACH => crate::vehicle::engine::turret::update_attached_weapon(world, e),
        crate::vehicle::engine::kayak::DECAY => crate::vehicle::engine::kayak::boat_decay(world, e),
        crate::vehicle::engine::kayak::LOW_PRIORITY => crate::vehicle::engine::kayak::low_priority_check(world, e),
        crate::vehicle::mlrs::fire::FIRE_NEXT => crate::vehicle::mlrs::fire::fire_next_rocket(world, e),
        crate::npc::navbuild::settle::CHECK => crate::npc::navbuild::settle::check_navmesh_settled(world, e),
        crate::vehicle::shore_drift::CHECK =>crate::vehicle::shore_drift::check_drift_to_shore(world, e),
        crate::vehicle::balloon_ground::UPDATE => crate::vehicle::balloon_ground::update_is_grounded(world, e),
        crate::vehicle::modular_car::ADMIN_BONUS => crate::vehicle::modular_car::admin_bonus(world, e),
        crate::vehicle::modular_car::lock::CLEAR_CODE_ENTRY_BLOCKED => crate::vehicle::modular_car::lock::clear_code_entry_blocked(world, e),
        crate::vehicle::base_vehicle::CLEAR_RECENT_DRIVER => crate::vehicle::base_vehicle::clear_recent_driver(world, e),
        crate::vehicle::parachute_end::DELAYED_DISMOUNT => crate::vehicle::parachute_end::delayed_dismount(world, e),
        crate::item_physics::parented::SLEEP_CHECK => crate::item_physics::parented::sleep_check_due(world, e),
        crate::vehicle::boat_load::CHECK_INVALID => crate::vehicle::boat_load::check_invalid_boat(world, e),
        crate::vehicle::push_action::FLIP_MONITOR => crate::vehicle::push_action::flip_monitor(world, e),
        crate::vehicle::ram_door::BUSY_TICK => crate::vehicle::ram_door::busy_tick(world, e),
        crate::vehicle::ram_door::NORMAL_BREAK_FORCE => crate::vehicle::ram_door::move_to_normal_break_force(world, e),
        crate::deployable::steering_wheel::CHECK_SEAT_CLIPPING => crate::deployable::steering_wheel::check_seat_clipping(world, e),
        crate::vehicle::boat_load::ACTUAL_DEATH => crate::vehicle::boat_load::actual_death(world, e),
        crate::vehicle::boat_load::DISMOUNT_ALL => crate::vehicle::boat_load::dismount_all_players(world, e),
        crate::vehicle::siege_explosive::ACTUALLY_EXPLODE => crate::vehicle::siege_explosive::actually_explode(world, e),
        crate::weapons::explosive::water::CHECK => crate::weapons::explosive::water::check(world, e),
        crate::vehicle::mounted_weapon::ATTACH => crate::vehicle::mounted_weapon::attach_weapons(world, e),
        crate::vehicle::siege_raise::CHECK_IF_TIPPED => crate::vehicle::siege_raise::check_if_tipped(world, e),
        crate::vehicle::mounted_weapon::UPDATE_CLIENT => crate::vehicle::mounted_weapon::update_client(world, e, true),
        "MetalDetectorSource.SpawnSources" => crate::metal_detector_source::spawn_sources(world, e),
        "MetalDetectorSource.Timeout" => super::kill::kill(world, e),
        crate::weapons::metal_detector::DETECT_LONG_RANGE => crate::weapons::metal_detector::detect_long_range(world, e),
        crate::weapons::metal_detector::SEND_NEAREST_DISTANCE => crate::weapons::metal_detector::send_nearest_distance(world, e),
        crate::weapons::fishing::CATCH_PROCESS => crate::weapons::fishing::catch_process(world, e),
        crate::weapons::fishing::PROCESS_INITIAL_CAST => crate::weapons::fishing::process_initial_cast(world, e),
        crate::weapons::fishing::RESET_LINE => crate::weapons::fishing::reset_landed(world, e),
        crate::weapons::boomerang_flight::DO_BOOMERANG_MOVE => crate::weapons::boomerang_flight::do_boomerang_move(world, e),
        crate::weapons::boomerang_flight::CHECK_RETURN_TO_HAND => crate::weapons::boomerang_flight::check_return_to_hand(world, e),
        crate::weapons::boomerang_flight::LATE_RPC => crate::weapons::boomerang_flight::late_rpc(world, e),
        super::shield::BLOCK_TICK => super::shield::run_block_tick(world, e),
        crate::weapons::chainsaw::ENGINE_TICK => crate::weapons::chainsaw::engine_tick(world, e),
        crate::weapons::chainsaw::ATTACK_TICK => crate::weapons::chainsaw::attack_tick(world, e),
        crate::weapons::chainsaw::DISABLE_HIT_EFFECTS => crate::weapons::chainsaw::disable_hit_effects(world, e),
        crate::weapons::chainsaw::DELAYED_STOP_ATTACK => crate::weapons::chainsaw::delayed_stop_attack(world, e),
        m if super::invoke_lockstep::is_kill(m) => super::kill::kill(world, e),
        super::invoke_lockstep::IDLE_DESTROY => super::world_item::idle_destroy(world, e),
        super::scheduled_death::SCHEDULED_DEATH => super::scheduled_death::scheduled_death(world, e),
        super::server_fall::METHOD => super::server_fall::server_fall(world, e),
        super::invoke_lockstep::DELAYED_SERVER_FALL => super::player_triggers::delayed_server_fall(world, e),
        super::invoke_lockstep::REMOVE_CORPSE => crate::combat::corpse::remove_corpse(world, e),
        super::invoke_lockstep::START_RAGDOLL => crate::animal::brain::start_ragdoll(world, e),
        super::force_triggers::ACTION => super::force_triggers::action(world, e),
        super::invoke_lockstep::DROP_REMOVE_ME => crate::combat::drop_loot::remove_me(world, e),
        super::invoke_lockstep::STOP_BONUS_GAME => crate::gather::tree::stop_bonus_game(world, e),
        super::invoke_lockstep::RESPAWN_BONUS => crate::gather::ore::respawn_bonus(world, e),
        crate::autoturret::spin::SET_FULLY_SPUN => crate::autoturret::spin::set_fully_spun(world, e),
        crate::autoturret::spin::STOP_MAIN_TRIGGER => crate::autoturret::spin::stop_main_trigger(world, e),
        crate::autoturret::spin::UPDATE_CONDITION_LOSS => crate::autoturret::spin::update_condition_loss(world, e),
        crate::guns::server_use::PROCESS_HIT => crate::guns::server_use::run_closure_hit(world, e, a.key.seq),
        super::invoke_lockstep::UPDATE_NETWORK_STAGE => crate::gather::stage::update_network_stage(world, e),
        super::invoke_lockstep::UPDATED_VISIBLE_HOLSTERED => super::holster::updated_visible_holstered_items(world, e),
        super::invoke_lockstep::DEFERRED_SERVER_UPDATE => super::player_inv_events::deferred_server_update(world, e),
        super::invoke_lockstep::SEND_SYNC_VARS => super::sync_vars::send_queue(world, e),
        super::invoke_lockstep::SEND_ITEM_UPDATE => super::world_item::send_item_update(world, e),
        crate::io::force_update::METHOD => crate::io::force_update::run(world, e),
        crate::io::force_update::XOR_DELAYED => crate::io::force_update::run_xor_delayed(world, e),
        m @ (crate::io::spawn_invokes::DRAIN
        | crate::io::spawn_invokes::PUSH_TARGETS
        | crate::io::spawn_invokes::TICK_PRESSURE
        | crate::io::spawn_invokes::SLIDING_UPDATE) => crate::io::spawn_invokes::run(world, e, m),
        crate::livestock::timers::FIRE => crate::livestock::timers::fire(world, e, a.key.seq),
        crate::spawn_group::dungeon_fresh::CHECK_BLOCKED => crate::spawn_group::dungeon_fresh::check_blocked(world, e),
        crate::base::bag::DELAYED_PLAYER_NOTIFY => crate::base::bag::delayed_player_notify(world, e),
        crate::loot::refresh_clock::SPAWN_LOOT =>crate::loot::refresh_clock::lockstep_spawn_loot(world, e),
        crate::loot::fridge::ELAPSED => {
            crate::loot::refresh_clock::end_lockstep_record(world, e);
            crate::loot::fridge::on_loot_refresh_elapsed(world, e);
        }
        "NPCVendingMachine.InstallFromVendingOrders" => crate::deployable::display::lockstep_install(world, e),
        crate::animal::brain::PLAY_SERVER_TICK => crate::animal::brain::run_montage(world, e),
        crate::animal::brain::CLEAN_EXPIRED_FACTS => crate::animal::brain::clean_expired_facts(world, e),
        crate::io::no_players_reset::CHECK => crate::io::no_players_reset::check(world, e),
        crate::world::destroy_outside_monument_port::CHECK => crate::world::destroy_outside_monument_port::run_check(world, e),
        crate::world::destroy_outside_monument_port::DESTROY => crate::world::destroy_outside_monument_port::destroy(world, e),
        crate::npc::brain::wake_trigger::TICK => crate::npc::brain::wake_trigger::tick_wake_aiz(world, e),
        crate::npc::brain::wake_trigger::SLEEP_AI => crate::npc::brain::wake_trigger::sleep_ai(world, e),
        m if crate::animal::brain::is_predator_invoke(m) => crate::animal::brain::run_predator_invoke(world, e, m, a.key.seq),
        super::inventory_tick::INVENTORY_UPDATE => super::inventory_tick::inventory_update(world, e, None),
        super::inventory_tick::TEAM_UPDATE => {
            if world.get::<super::player::Player>(e).is_some() {
                crate::teams::update::team_update(world, e, false);
            }
        }
        crate::building::block::STOP_DEMOLISHABLE => crate::building::block::stop_flag(world, e, crate::building::block::flags::DEMOLISH),
        crate::building::block::STOP_ROTATABLE => crate::building::block::stop_flag(world, e, crate::building::block::flags::CAN_ROTATE),
        crate::teams::update::DELAYED_TEAM_UPDATE => super::player_life::delayed_team_update(world, e),
        crate::metabolism::offline::METHOD => crate::metabolism::offline::handler_run(world, e),
        crate::privilege::cupboard::DELAYED_UPDATE => crate::privilege::cupboard::delayed_update(world, e),
        crate::loot::player_loot::SEND_UPDATE => crate::loot::player_loot::run_send_update(world, e),
        #[cfg(feature = "physx")]
        crate::item_physics::physx::heli_collision::DELAYED_IMPACT_DAMAGE => crate::item_physics::physx::heli_collision::delayed(world, e),
        super::loot_rads::INFLICT => super::loot_rads::inflict_rads_from_container(world, e),
        super::loot_rads::CHECK => super::loot_rads::check_rads_in_container(world, e),
        crate::clans::HANDLE_EVENTS => crate::clans::tracker::handle_events(world),
        "NPCVendingMachine.Refill" | "NPCVendingMachine.HourCheck" => crate::deployable::display::run_npc_invoke(world, e, a.key.method),
        _ => return false,
    }
    true
}

/// NPCShopKeeper.DelayedSleepEnd → BasePlayer.EndSleeping, a loaded NPC's (one spawned live isn't asleep): `Sleeping`
/// off its record, its invokes, the forced collider refresh, and `RunOfflineMetabolism(false)`.
fn npc_end_sleeping(world: &mut World, e: Entity) {
    if !super::player_flags::is_sleeping(world, e) {
        return;
    }
    if let Some(bp) = world.get_mut::<super::saved::Restored>(e).as_mut().and_then(|r| r.0.base_player.as_mut()) {
        bp.player_flags &= !super::player::flags::SLEEPING;
    }
    super::network::send_network_update(world, e);
    super::player::end_sleeping_invokes(world, e);
    super::colliders::refresh_due(world, e, true);
    super::bot_colliders::add(world, e);
    super::server_fall::set_server_fall(world, e, false);
    cancel_invoke(world, e, "BasePlayer.OfflineMetabolism");
    crate::plugins::hooks::player_sleep_ended(world, e);
}
