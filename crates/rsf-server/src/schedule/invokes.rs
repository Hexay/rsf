//! Runs the due `entity::invoke` calls (Inbound schedule).

use bevy_ecs::prelude::*;

use crate::entity::invoke::{Invoke, begin, repeat_in, take_due};
use crate::entity::invoke_lockstep::rearm;
use crate::entity::{kill, torch, world_item};
use crate::gather::{ore, stage, tree};
use crate::sim::SimTime;

/// Every due `entity::invoke` call, in `InvokeHandler.LateUpdate`'s slot of the frame.
pub fn run_late_invokes(world: &mut World) {
    crate::entity::invoke_tick::begin_invokes(world);
    crate::item_physics::pose_sync::resume(world);
    run(world);
    crate::spawn_group::anchored::run_later(world);
    crate::item_physics::net_position::run(world);
    crate::item_physics::net_position::run_late(world);
    // TODO(exact): InvokeHandler runs its curList in add order; bites go after the other late kinds
    crate::animal::puppet::land_late_bites(world);
    crate::animal::brain::land_due_bites(world);
    crate::animal::brain::land_due_predator_invokes(world);
    crate::animal::brain::land_due_montages(world);
    crate::events::bradley::spawner::frame(world);
    crate::item_physics::net_position::run_fixed_late(world);
}

fn run(world: &mut World) {
    for (at, e, kind) in take_due(world) {
        if world.get_entity(e).is_err() || !begin(world, e, kind) {
            continue;
        }
        match kind {
            Invoke::KillMessage | Invoke::Kill(crate::entity::invoke_lockstep::kill::KILL_MESSAGE) => {
                crate::entity::networkable_port::kill_message(world, e);
            }
            Invoke::Kill(_) => kill::kill(world, e),
            Invoke::StopBonusGame => tree::stop_bonus_game(world, e),
            Invoke::RespawnBonus => ore::respawn_bonus(world, e),
            Invoke::UpdateNetworkStage => stage::update_network_stage(world, e),
            Invoke::SendItemUpdate => world_item::send_item_update(world, e),
            Invoke::ForceUpdateOutputs => crate::io::force_update::run(world, e),
            Invoke::IdleDestroy => world_item::idle_destroy(world, e),
            Invoke::ItemSleepCheck => crate::item_physics::parented::sleep_check_due(world, e),
            Invoke::DelayedServerFall => crate::entity::player_triggers::delayed_server_fall(world, e),
            Invoke::UpdatedVisibleHolsteredItems => crate::entity::holster::updated_visible_holstered_items(world, e),
            Invoke::DeferredServerUpdate => crate::entity::player_inv_events::deferred_server_update(world, e),
            Invoke::ClearEquipping => crate::base::locker::clear_equipping(world, e),
            Invoke::GroundWatch => crate::building::ground_watch::on_physics_neighbour_changed(world, e),
            Invoke::Door(t) => crate::base::gesture_door::run(world, e, t),
            Invoke::Bow(t) => crate::guns::compound_bow::run(world, e, t),
            Invoke::Vine(t) => crate::vehicle::vine::run_timer(world, e, t),
            Invoke::Zipline(t) => crate::vehicle::zipline::run_timer(world, e, t),
            Invoke::Deployable(t) => crate::deployable::run_timer(world, e, t),
            Invoke::SpawnLoot(c) if c.action == crate::loot::fridge::ELAPSED => crate::loot::fridge::on_loot_refresh_elapsed(world, e),
            Invoke::SpawnLoot(_) => crate::loot::refresh::countdown_ran_out(world, e),
            Invoke::AttachWeapons => crate::vehicle::mounted_weapon::attach_weapons(world, e),
            Invoke::MountedWeaponUpdateClient => crate::vehicle::mounted_weapon::update_client(world, e, true),
            Invoke::AdminBonus => crate::vehicle::modular_car::admin_bonus(world, e),
            Invoke::CarCodeEntryUnblock => crate::vehicle::modular_car::lock::clear_code_entry_blocked(world, e),
            Invoke::HorseEat => {
                // Re-armed first: an unhitched horse cancels it.
                rearm(world, e, kind, crate::vehicle::horse_hitch::EAT_PERIOD);
                crate::vehicle::horse_hitch::eat_from_hitch(world, e);
            }
            Invoke::HorseFood(t) => crate::vehicle::horse_food::run_timer(world, e, t),
            #[cfg(feature = "physx")]
            Invoke::TowTrigger(active) => crate::vehicle::horse_tow::set_trigger(world, e, active),
            Invoke::FinishStartingEngine => crate::vehicle::engine::finish_starting_engine(world, e),
            Invoke::EnableSiegePhysics => crate::vehicle::modular_car::lift_hold::enable_physics(world, e),
            Invoke::StartRagdoll => crate::animal::brain::start_ragdoll(world, e),
            Invoke::DropRemoveMe => crate::combat::drop_loot::remove_me(world, e),
            Invoke::ClearRecentDriver => crate::vehicle::base_vehicle::clear_recent_driver(world, e),
            Invoke::ParachuteDismount => crate::vehicle::parachute_end::delayed_dismount(world, e),
            Invoke::RemoveCorpse => crate::combat::corpse::remove_corpse(world, e),
            Invoke::TrainSignalRefresh => crate::vehicle::engine::train_signal::refresh_timer(world, e),
            Invoke::CheckInvalidBoat => crate::vehicle::boat_load::check_invalid_boat(world, e),
            Invoke::BoatActualDeath => crate::vehicle::boat_load::actual_death(world, e),
            Invoke::DelayedModsChanged => crate::guns::mods_changed::delayed_mods_changed(world, e),
            Invoke::ForceUpdateTriggers => crate::entity::force_triggers::action(world, e),
            Invoke::ResetEngineToNormal => crate::vehicle::engine::train_damage::reset_engine_to_normal(world, e),
            Invoke::RhibCentreBack => crate::vehicle::engine::rhib_release::centre_back(world, e),
            Invoke::DestroyThisBarrier => crate::vehicle::engine::train_barricade::destroy_this_barrier(world, e),
            Invoke::PushForceTick => crate::vehicle::engine::train_barricade::push_force_tick(world, e),
            Invoke::DismountAllPlayers => crate::vehicle::boat_load::dismount_all_players(world, e),
            Invoke::BalloonScheduleOff => crate::vehicle::engine::boat::balloon_schedule_off(world, e),
            Invoke::SiegeExplode => crate::vehicle::siege_explosive::actually_explode(world, e),
            Invoke::ExplosiveWaterCheck => crate::weapons::explosive::water::check(world, e),
            Invoke::HeliTurretRefresh => crate::vehicle::engine::turret::refresh_invoke(world, e),
            Invoke::Livestock(t) => crate::livestock::timers::ran_out(world, e, t),
            Invoke::DungeonCheckBlocked => crate::spawn_group::dungeon_fresh::check_blocked(world, e),
            Invoke::BagPlayerNotify => crate::base::bag::delayed_player_notify(world, e),
            Invoke::Event(t) => crate::events::run_timer(world, e, t),
            Invoke::SendSyncVars => crate::entity::sync_vars::send_packed_sync_var_queue(world, e),
            Invoke::EnvSyncUpdateNetwork => crate::metabolism::env_sync::update_network(world, e),
            #[cfg(feature = "physx")]
            Invoke::DelayedImpactDamage => crate::item_physics::physx::heli_collision::delayed(world, e),
            Invoke::CraneUpdateParams => crate::vehicle::crane_params::update_params(world, e),
            Invoke::DetectLongRange => crate::weapons::metal_detector::detect_long_range(world, e),
            Invoke::SendNearestDistance => crate::weapons::metal_detector::send_nearest_distance(world, e),
            Invoke::CatchProcess => crate::weapons::fishing::catch_process(world, e),
            Invoke::ProcessInitialCast => crate::weapons::fishing::process_initial_cast(world, e),
            Invoke::FishingResetLine => crate::weapons::fishing::reset_landed(world, e),
            Invoke::DoBoomerangMove => crate::weapons::boomerang_flight::do_boomerang_move(world, e),
            Invoke::CheckReturnToHand => crate::weapons::boomerang_flight::check_return_to_hand(world, e),
            Invoke::BoomerangLateRpc => crate::weapons::boomerang_flight::late_rpc(world, e),
            Invoke::ShopkeeperGreeting => crate::npc::shopkeeper::greeting_invoke(world, e),
            Invoke::MachineRefill => crate::deployable::display::refill_invoke(world, e),
            Invoke::CleanExpiredFacts => {
                rearm(world, e, kind, 1.0);
                crate::animal::brain::clean_expired_facts(world, e);
            }
            Invoke::ShieldBlockTick =>crate::entity::shield::run_block_tick(world, e),
            Invoke::SetFullySpun => crate::autoturret::spin::set_fully_spun(world, e),
            Invoke::StopMainTrigger => crate::autoturret::spin::stop_main_trigger(world, e),
            Invoke::SpinConditionLoss => {
                let next = at + 1.0 - world.resource::<SimTime>().seconds();
                repeat_in(world, e, kind, next);
                crate::autoturret::spin::update_condition_loss(world, e);
            }
            Invoke::InflictRads | Invoke::CheckRads => crate::entity::loot_rads::run_on_clock(world, e, kind, at),
            Invoke::DelayedHits => crate::guns::server_use::run_delayed_hits(world, e),
            Invoke::DebrisCooledDown => crate::item_physics::gib::on_cooled_down(world, e),
            Invoke::FlameTick => crate::weapons::flamethrower::flame_tick(world, e, at),
            Invoke::StopFlameState => crate::weapons::flamethrower::stop_flame_state(world, e),
            Invoke::ChainsawEngineTick | Invoke::ChainsawAttackTick => {
                // Re-armed first: the tick may stop the engine, which cancels it.
                rearm(world, e, kind, crate::weapons::chainsaw::TICK);
                if kind == Invoke::ChainsawEngineTick {
                    crate::weapons::chainsaw::engine_tick(world, e);
                } else {
                    crate::weapons::chainsaw::attack_tick(world, e);
                }
            }
            Invoke::ChainsawDisableHitEffects => crate::weapons::chainsaw::disable_hit_effects(world, e),
            Invoke::ChainsawDelayedStopAttack => crate::weapons::chainsaw::delayed_stop_attack(world, e),
            Invoke::UseFuel => {
                torch::use_fuel(world, e);
                // InvokeRepeating keeps its own period, not the frame it ran on.
                let next = at + 1.0 - world.resource::<SimTime>().seconds();
                repeat_in(world, e, kind, next);
            }
            Invoke::WaterBallLand => crate::liquid::throw::on_land(world, e),
            Invoke::FillCheck => {
                let next = at + crate::liquid::fill::FILL_PERIOD - world.resource::<SimTime>().seconds();
                repeat_in(world, e, kind, next);
                crate::liquid::fill::fill_check(world, e);
            }
            Invoke::LiquidFireTick => {
                let rate = crate::liquid::weapon::fields(world, e).map_or(0.2, |f| f.fire_rate);
                let next = at + rate - world.resource::<SimTime>().seconds();
                repeat_in(world, e, kind, next);
                crate::liquid::weapon::fire_tick(world, e);
            }
            Invoke::ProcessResources => {
                let rate = crate::deployable::quarry::fields(world, e).map_or(5.0, |f| f.process_rate);
                let next = at + rate - world.resource::<SimTime>().seconds();
                repeat_in(world, e, kind, next);
                crate::deployable::quarry::process_resources(world, e);
            }
        }
    }
}
