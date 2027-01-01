//! Named schedules and their rates. Every loop runs [`Inbound`]; [`Network`] and [`Housekeeping`]
//! run when their [`FixedRate`] is due, in that order, so one instant always runs
//! Inbound → Network → Housekeeping. Each schedule's systems are chained: execution order is
//! the order written here, not left to the executor.

pub mod invokes;

use std::time::Duration;

use bevy_ecs::prelude::*;
use bevy_ecs::schedule::{ScheduleConfigs, ScheduleLabel};
use bevy_ecs::system::ScheduleSystem;

use crate::conn::{auth, dispatch, housekeeping};
use crate::determinism::start::StartFrame;
use crate::entity::{admission, inventory, life_story, network, trees};

/// Drain the inbox: lifecycle messages, ticks, auth results, then the moved players' positions
/// (vanilla finalizes ticks every frame). Every loop.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Inbound;

/// Subscriptions, snapshots, EnterGame, presence, server fall, at `player.tickrate_sv`.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Network;

/// A split step's only work (`Sim::step`): a joining member's handshake messages and auth.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Handshake;

/// Timeouts and status, at 1 Hz.
#[derive(ScheduleLabel, Debug, Clone, PartialEq, Eq, Hash)]
pub struct Housekeeping;

pub const HOUSEKEEPING_PERIOD: Duration = Duration::from_secs(1);

/// A fixed-rate deadline. A late run does not queue the runs it missed: the next deadline is
/// one period after the missed one, or after `now` if that is already past.
#[derive(Debug, Clone)]
pub struct FixedRate {
    period: Duration,
    next: Duration,
}

impl FixedRate {
    /// First due at `start`.
    pub fn new(period: Duration, start: Duration) -> Self {
        Self {
            period,
            next: start,
        }
    }

    pub fn period(&self) -> Duration {
        self.period
    }

    pub fn next(&self) -> Duration {
        self.next
    }

    /// True (and advances) when `now` has reached the deadline.
    pub fn due(&mut self, now: Duration) -> bool {
        if now < self.next {
            return false;
        }
        self.next += self.period;
        if self.next <= now {
            self.next = now + self.period;
        }
        true
    }
}

/// `BasePlayer.ServerUpdateParallel` from its GatherPlayersToUpdate on. Under lockstep it runs where vanilla's
/// ServerCycle does; elsewhere a step's sends must also hold what the rest of the step changed, so it runs late.
fn player_updates() -> ScheduleConfigs<ScheduleSystem> {
    (
        admission::gather_players_to_update,
        crate::occlusion::update,
        crate::entity::player_grid::move_dirty,
        crate::entity::valid_bounds::kill_invalid_positions,
        network::send_network_positions,
        admission::connected_players_update,
    )
        .chain()
}

/// The frame's FixedUpdates: before or after its messages, see `clocks::fixed::order_steps`.
fn fixed_steps() -> ScheduleConfigs<ScheduleSystem> {
    (
        crate::clocks::fixed::begin_frame,
        crate::events::fixed_update,
        crate::deployable::signs::sculpture_mesh::fixed_update,
        crate::deployable::excavator::fixed_update,
        crate::vehicle::engine::fixed_update,
        crate::vehicle::mlrs::fixed_update,
        crate::deployable::sam::fixed_update,
        crate::weapons::fixed_step,
        crate::physics::after_sync_steps,
    )
        .chain()
}

pub fn add_schedules(world: &mut World) {
    let mut inbound = Schedule::new(Inbound);
    inbound.add_systems(
        (
            // A step holds the messages of vanilla's next frame, so its ServerCycle runs before them (a
            // RespawnAt's frame doesn't count); a lockstep step is one vanilla frame: Net.sv.Cycle first.
            (
                crate::entity::warm_cache::install,
                crate::item_physics::pose_sync::frame_start,
                life_story::update.run_if(not(resource_exists::<StartFrame>)),
                crate::missions::frame.run_if(not(resource_exists::<StartFrame>)),
                crate::metabolism::tod::update,
                crate::clocks::fixed::order_steps,
                fixed_steps().run_if(crate::clocks::fixed::steps_first),
                // FixedUpdate's trigger callbacks precede Update's messages (phase-terrainslice-s1)
                crate::vehicle::hurt::frame,
                (crate::vehicle::hurt_ex::frame, crate::vehicle::push_trigger::frame, crate::parent::trigger::step).chain(),
                crate::world::monument_ladders::frame,
                (
                    crate::deployable::turrets::trigger_step,
                    crate::deployable::electric::tin_can_trigger::step,
                    crate::deployable::display::stash::trigger_step,
                    crate::deployable::traps::trigger::step,
                    crate::deployable::car_lift::zone::frame,
                )
                    .chain(),
                (
                    crate::base::door_push::frame,
                    // the step's collision callbacks, after its trigger ones
                    crate::item_physics::step_bodies.run_if(resource_exists::<StartFrame>),
                    crate::vehicle::track_pins::run_before_messages,
                    crate::vehicle::track_step::before_messages,
                )
                    .chain(),
                crate::item::removes::heartbeat_slot,
                dispatch::on_network_message,
                life_story::update.run_if(resource_exists::<StartFrame>),
                crate::missions::frame.run_if(resource_exists::<StartFrame>),
            )
                .chain(),
            (auth::routine::advance, auth::auth_poll).chain(),
            crate::entity::antihack::antihack_frame,
            housekeeping::apply_pending_kicks,
            crate::stability::cycle,
            crate::building::skin::run_skin_queue,
            crate::privilege::frame,
            crate::base::frame,
            crate::building::block::placed_timers,
            (
                (
                    crate::vehicle::track_step::before_fixed,
                    fixed_steps().run_if(not(crate::clocks::fixed::steps_first)),
                    crate::vehicle::track_step::after_fixed,
                    crate::item_physics::step_bodies,
                )
                    .chain()
                    .run_if(not(resource_exists::<StartFrame>)),
                (crate::item_physics::pose_sync::server_cycle, crate::vehicle::mount::player_sync_cycle).chain(),
                // ServerMgr.Update, after every FixedUpdate: BasePlayer.ServerCycle, i.e. ServerUpdateParallel then
                // BotColliderWorkQueue (lockstep only: replays' player RefreshColliderSize draws share its stream),
                // then GrowableEntity.BudgetedUpdate
                player_updates().run_if(resource_exists::<StartFrame>),
                crate::entity::bot_colliders::run.run_if(resource_exists::<crate::rand::shared::Shared>),
                crate::farming::frame,
                crate::metabolism::offline::run,
                crate::populate::collider_pins::frame,
                crate::events::frame,
            )
                .chain(),
            inventory::run_due_updates.run_if(not(resource_exists::<StartFrame>)),
            crate::combat::tick::combat_tick,
            crate::weapons::frame,
            (
                crate::io::industrial::adaptor::poll_dirty,
                crate::loot::panel::loot_tick,
                crate::loot::hackable::frame,
                crate::deep_sea::frame,
                crate::clocks::frame,
                crate::entity::file_request::cycle,
                crate::notify::missions::frame.run_if(not(resource_exists::<StartFrame>)),
            )
                .chain(),
            crate::populate::pinned::frame,
            (
                // ServerMgr.Update: FlameTurret, AutoTurret and GunTrap.BudgetedUpdate come before NpcManagers.Tick
                (
                    crate::deployable::turrets::flame::run_queue,
                    crate::autoturret::update,
                    crate::deployable::turrets::run_queue,
                    crate::weapons::fishing::run_queue,
                )
                    .chain(),
                crate::npc::brain::navtiles::frame,
                crate::animal::puppet::frame,
                crate::animal::brain::frame,
                // ServerMgr.Update: SwimmingNPC.BudgetedSwim follows CritterAnimalFSM.BudgetedUpdate
                // then RustNavMeshAgent.TickEnabledComponents
                (crate::animal::swim_tick::frame, crate::animal::shark::frame, crate::animal::brain::agents::frame).chain(),
                crate::npc::brain::frame,
                crate::events::dump::late,
                crate::vehicle::frame,
                crate::parent::trigger::frame,
                crate::world::safe_zone_trigger::frame,
                crate::plugins::zone_hooks::frame,
                crate::vehicle::hurt::ticks,
                (crate::vehicle::hurt_ex_tick::ticks, crate::vehicle::push_trigger::hack_disable_ticks).chain(),
                crate::vehicle::trigger_mount::ticks,
                crate::deployable::elevator::triggers::frame,
                crate::io::frame,
                crate::autoturret::run_own_invokes,
                (crate::deployable::sam::update, crate::deployable::market::drone_step::frame).chain(),
            )
                .chain(),
            (
                player_updates().run_if(not(resource_exists::<StartFrame>)),
                (crate::deployable::signs::sculpture_data::process_sculpture_updates, life_story::run_queue).chain(),
                crate::spawn_group::junk_water::run_list,
                crate::io::industrial::run_queue,
                crate::notify::missions::frame.run_if(resource_exists::<StartFrame>),
                // the tap steps in a ServerMgr.Update postfix: after its life story, junk pile and industrial queues
                crate::scenario::frame,
                crate::notify::contacts::frame,
                crate::teams::update::frame,
                crate::clans::frame,
                crate::spawn_group::boat_ai::run_queue,
            )
                .chain(),
            (trees::send_pending_trees, crate::io::industrial::adaptor::run_sort_queue, crate::vehicle::engine::train_signal::frame).chain(),
            (
                // then BaseAIBrain.Start of what Update spawned (the tap's scenario): Unity's delayed Start, before coroutines
                (crate::entity::holster::watch_holdables, crate::missions::acquire::on_items_added, crate::npc::brain::attach_spawned).chain(),
                crate::populate::tick::mid_frame,
                crate::spawn_group::tick::mid_frame,
                crate::spawn_group::boat::mid_frame,
                crate::events::bradley::deploy::mid_frame,
                crate::deep_sea_open::mid_frame,
                // NpcShootingComponent.Update and ZiplineMountable.Update: after ServerMgr's, which stood first
                (crate::npc::sci2::guns, crate::vehicle::zipline::ride::frame, crate::deployable::car_lift::platform::animate, invokes::run_late_invokes).chain(),
                // an `Invoke`: InvokeHandler.LateUpdate every frame, not the 16 Hz Network pass
                (crate::entity::group_pins::seed, crate::clocks::late_sends, network::update_network_groups).chain(),
                (crate::entity::server_fall::update, crate::notify::gesture::late_update).chain(),
                crate::events::bradley::late_update,
                (crate::entity::invoke_tick::late_update_handlers, crate::loot::player_loot::late_send_updates, crate::vehicle::push_trigger::late_update).chain(),
                (crate::vehicle::ram_attack::late_update, crate::deployable::signs::sculpture_mesh::process_queue).chain(),
                crate::npc::brain::attach_spawned,
                crate::io::late_update,
                // vanilla's det-spawns: junk piles' resumes come before SpawnGroupTick's
                crate::spawn_group::junk::end_of_frame,
                crate::spawn_group::tick::end_of_frame,
                crate::spawn_group::boat::end_of_frame,
                crate::events::bradley::deploy::end_of_frame,
                crate::populate::tick::end_of_frame,
                (crate::npc::navbuild::end_of_frame, crate::persist::save_regularly).chain(),
            )
                .chain(),
        )
            .chain(),
    );

    let mut net = Schedule::new(Network);
    net.add_systems(
        (
            crate::privilege::refresh_protected_minutes,
            crate::occlusion::update,
            crate::craft::workbench::update_triggers,
            crate::io::detector::update_triggers,
            crate::vehicle::horse_food::update_triggers,
            #[cfg(feature = "physx")]
            crate::vehicle::horse_tow::update_triggers,
            crate::admin::mute::update_player_mutes,
        )
            .chain(),
    );

    let mut hk = Schedule::new(Housekeeping);
    hk.add_systems(
        (
            housekeeping::kick_unresponsive,
            auth::routine::kick_auth_timed_out,
            housekeeping::log_status,
            crate::populate::drain_despawned,
        )
            .chain(),
    );

    let mut handshake = Schedule::new(Handshake);
    handshake.add_systems((dispatch::on_network_message, auth::auth_poll).chain());

    let mut schedules = world.get_resource_or_init::<Schedules>();
    schedules.insert(handshake);
    schedules.insert(inbound);
    schedules.insert(net);
    schedules.insert(hk);
}
