//! Deployable and electrical `[RPC_Server]` families (switches, lights, signs, phones, media,
//! games, farming, shops, displays, racks, traps, mailboxes, quarries): the call resolves to its declaring class through
//! surface.json, that declaration's guards run as the generated `OnRpcMessage` runs them, then
//! the family's port. Status and what is not ported: docs/server/DEPLOYABLES.md.

pub mod anchor;
pub mod boat_finish;
pub mod boat_lock;
pub mod boat_netting;
pub mod boat_station;
pub mod boat_station_blockers;
pub mod boat_station_owner;
pub mod boat_station_wheel;
mod boat_vector;
pub mod car_lift;
pub mod ctx;

pub mod display;
pub mod electric;
pub mod elevator;
pub mod excavator;
pub mod farm;
pub mod games;
pub mod mailbox;
pub mod market;
pub mod media;
pub mod quarry;
pub mod racks;
pub mod rentable;
pub mod sail;
pub mod sam;
pub mod signs;
pub mod sky_lantern_port;
pub mod small;
pub mod small_engine;
pub mod steering_wheel;
pub mod traps;
pub mod turrets;

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use crate::entity::rpc_server::RpcError;
use crate::entity::save::SaveInfo;
use crate::vehicle::engine::coaling_tower;
use ctx::Rpc;

pub type Handler = fn(&mut World, &Rpc) -> Result<(), RpcError>;

/// The family ports, by `Class.Method`.
fn handler(key: &str) -> Option<Handler> {
    electric::handler(key)
        .or_else(|| signs::handler(key))
        .or_else(|| media::handler(key))
        .or_else(|| games::handler(key))
        .or_else(|| farm::handler(key))
        .or_else(|| display::handler(key))
        .or_else(|| racks::handler(key))
        .or_else(|| traps::handler(key))
        .or_else(|| mailbox::handler(key))
        .or_else(|| market::handler(key))
        .or_else(|| rentable::handler(key))
        .or_else(|| quarry::handler(key))
        .or_else(|| excavator::handler(key))
        .or_else(|| coaling_tower::handler(key))
        .or_else(|| boat_station::handler(key))
        .or_else(|| crate::base::lift::handler(key))
        .or_else(|| steering_wheel::handler(key))
        .or_else(|| crate::privilege::vehicle_privilege::handler(key))
        .or_else(|| sail::handler(key))
        .or_else(|| anchor::handler(key))
        .or_else(|| small_engine::handler(key))
        .or_else(|| car_lift::rpc::handler(key))
        .or_else(|| small::pattern_firework::handler(key))
        .or_else(|| crate::building::wallpaper::pickup::handler(key))
        .or_else(|| (key == "BasePortal.RPC_UsePortal").then_some(crate::events::portal_use::rpc_use_portal as Handler))
        .or_else(|| (key == "SleepingBagCamper.ServerClearBed").then_some(crate::base::bag_camper::server_clear_bed as Handler))
        .or_else(|| (key == "DigitSendCodeLock.OnDigitEntered").then_some(crate::base::digit_lock::on_digit_entered as Handler))
        .or_else(|| (key == "ElevatorLift.Server_RaiseLowerFloor").then_some(elevator::lift::rpc_raise_lower_floor as Handler))
        .or_else(|| (key == "HackableLockedCrate.RPC_Hack").then_some(crate::loot::hackable::rpc_hack as Handler))
        .or_else(|| (key == "FreeableLootContainer.RPC_FreeCrateTimer").then_some(crate::loot::freeable::rpc_free_crate_timer as Handler))
        .or_else(|| (key == "FreeableLootContainer.RPC_FreeCrate").then_some(crate::loot::freeable::rpc_free_crate as Handler))
        .or_else(|| (key == "WorldItem.PickupTimer").then_some(crate::loot::pickup::rpc_pickup_timer as Handler))
        .or_else(|| (key == "CollectableEasterEgg.RPC_StartPickUp").then_some(crate::events::hunt::rpc_start_pick_up as Handler))
        .or_else(|| (key == "CollectableEasterEgg.RPC_PickUp").then_some(crate::events::hunt::rpc_pick_up as Handler))
}

/// Delayed calls of the families (`Invoke` targets).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    Electric(electric::Timer),
    Signs(signs::Timer),
    Media(media::Timer),
    Games(games::Timer),
    Farm(farm::Timer),
    Display(display::Timer),
    Racks(racks::Timer),
    Traps(traps::Timer),
    Elevator(elevator::lift::Timer),
    Sail(sail::Timer),
    Anchor(anchor::Timer),
    Rentable(rentable::Timer),
    PlayerBoat(crate::vehicle::player_boat_damage::Timer),
    Market(market::Timer),
    CoalingTower(coaling_tower::Timer),
    /// `ExcavatorArm.ProduceResources` outside lockstep (repeating)
    ExcavatorProduce,
    /// `FlameTurret.MovementUpdate` (repeating 0.1 s)
    FlameMovement,
    /// `Beehive.HiveUpdateTick` (repeating 1 s)
    HiveUpdateTick,
    /// `BoatBuildingStation.ClearCooldown`
    BoatClearCooldown,
    /// `PlayerBoatLock.ClearCodeEntryBlocked`
    WheelClearCodeEntryBlocked,
    /// `PlayerBoat.StartDeployAndEditCoolDown`
    BoatStartDeployAndEditCoolDown,
    /// `PlayerBoat.ClearDeployAndEditCoolDown`
    BoatClearDeployAndEditCoolDown,
    /// `PlayerBoat.CheckForPlayersAboard`
    BoatCheckForPlayersAboard,
    /// `BuildingBlock.CheckWallpaper`
    CheckWallpaper,
}

impl Timer {
    /// The vanilla method lockstep's handler runs it under (`entity::invoke_lockstep`); `None`
    /// stays on ours' clock.
    pub fn method(self) -> Option<&'static str> {
        match self {
            Self::Signs(t) => Some(t.method()),
            Self::Racks(t) => Some(t.method()),
            Self::Media(t) => Some(t.method()),
            Self::Electric(t) => t.method(),
            Self::Display(t) => t.method(),
            Self::Elevator(t) => Some(t.method()),
            Self::Sail(t) => Some(t.method()),
            Self::Anchor(t) => Some(t.method()),
            Self::Rentable(t) => Some(t.method()),
            Self::PlayerBoat(t) => Some(t.method()),
            Self::Games(t) => t.method(),
            Self::Market(t) => Some(t.method()),
            Self::CoalingTower(t) => Some(t.method()),
            Self::FlameMovement => Some(turrets::flame::MOVEMENT_UPDATE),
            Self::CheckWallpaper => Some(crate::building::wallpaper::loss::CHECK_WALLPAPER),
            _ => None,
        }
    }
}

/// Lockstep's handler running `method` on `e`; false when no [`Timer`] runs under it.
pub fn run_method(world: &mut World, e: Entity, method: &str) -> bool {
    let handled = signs::Timer::ALL.map(Timer::Signs).into_iter()
        .chain(racks::Timer::ALL.map(Timer::Racks))
        .chain(electric::Timer::ALL.map(Timer::Electric))
        .chain(display::Timer::ALL.map(Timer::Display))
        .chain(media::Timer::ALL.map(Timer::Media))
        .chain(elevator::lift::Timer::ALL.map(Timer::Elevator))
        .chain(sail::Timer::ALL.map(Timer::Sail))
        .chain(anchor::Timer::ALL.map(Timer::Anchor))
        .chain(rentable::Timer::ALL.map(Timer::Rentable))
        .chain(crate::vehicle::player_boat_damage::Timer::ALL.map(Timer::PlayerBoat))
        .chain(games::Timer::LOCKSTEP.map(Timer::Games))
        .chain(market::Timer::ALL.map(Timer::Market))
        .chain(coaling_tower::Timer::ALL.map(Timer::CoalingTower))
        .chain([Timer::FlameMovement, Timer::CheckWallpaper]);
    let Some(t) = handled.into_iter().find(|t| t.method() == Some(method)) else { return false };
    run_timer(world, e, t);
    true
}

/// `OnInventoryDirty` / `OnItemAddedOrRemoved` of the storages that watch their contents, after a player's move or an
/// item's removal.
pub fn on_inventory_dirty(world: &mut World, storage: Entity) {
    if crate::vehicle::horse_inventory::loot::is_horse(world, storage) {
        crate::vehicle::horse_inventory::loot::on_inventory_dirty(world, storage);
    } else if ctx::is(world, storage, "SlotMachineStorage") {
        games::slot_machine::on_inventory_dirty(world, storage);
    } else if ctx::is(world, storage, games::card_host::STORAGE) {
        games::card_rpc::player_storage_changed(world, storage);
    } else if ctx::is(world, storage, market::terminal::CLASS) {
        market::terminal::on_item_added_or_removed(world, storage);
    } else if ctx::is(world, storage, electric::torch_holder::CLASS) {
        electric::torch_holder::on_item_added_or_removed(world, storage);
    }
    small_engine::on_inventory_dirty(world, storage);
    crate::vehicle::engine::coaling_unload::on_inventory_dirty(world, storage);
}

/// Runs a due [`Timer`].
pub fn run_timer(world: &mut World, e: Entity, timer: Timer) {
    match timer {
        Timer::Electric(t) => electric::run_timer(world, e, t),
        Timer::Signs(t) => signs::run_timer(world, e, t),
        Timer::Media(t) => media::run_timer(world, e, t),
        Timer::Games(t) => games::run_timer(world, e, t),
        Timer::Market(t) => market::run_timer(world, e, t),
        Timer::CoalingTower(t) => coaling_tower::run_timer(world, e, t),
        Timer::Farm(t) => farm::run_timer(world, e, t),
        Timer::Display(t) => display::run_timer(world, e, t),
        Timer::Racks(t) => racks::run_timer(world, e, t),
        Timer::Traps(t) => traps::run_timer(world, e, t),
        Timer::Elevator(t) => elevator::lift::run_timer(world, e, t),
        Timer::Sail(t) => sail::run_timer(world, e, t),
        Timer::Anchor(t) => anchor::run_timer(world, e, t),
        Timer::Rentable(t) => rentable::run_timer(world, e, t),
        Timer::PlayerBoat(t) => crate::vehicle::player_boat_damage::run_timer(world, e, t),
        Timer::ExcavatorProduce => excavator::run_timer(world, e),
        Timer::FlameMovement => turrets::flame::run_movement(world, e),
        Timer::HiveUpdateTick => small::beehive::hive_update_tick(world, e),
        Timer::BoatClearCooldown => boat_station::clear_cooldown(world, e),
        Timer::WheelClearCodeEntryBlocked => boat_lock::clear_code_entry_blocked(world, e),
        Timer::BoatStartDeployAndEditCoolDown => crate::vehicle::player_boat::start_deploy_and_edit_cool_down(world, e),
        Timer::BoatClearDeployAndEditCoolDown => crate::vehicle::player_boat::clear_deploy_and_edit_cool_down(world, e),
        Timer::BoatCheckForPlayersAboard => crate::vehicle::player_boat_aboard::run_timer(world, e),
        Timer::CheckWallpaper => crate::building::wallpaper::loss::check(world, e),
    }
}

/// `ServerInit` of the families' entities (spawned, placed or restored).
pub fn server_init(world: &mut World, e: Entity) {
    if world.get::<crate::entity::Networkable>(e).is_none() {
        return;
    }
    electric::server_init(world, e);
    signs::server_init(world, e);
    media::server_init(world, e);
    games::server_init(world, e);
    market::server_init(world, e);
    rentable::server_init(world, e);
    farm::server_init(world, e);
    display::server_init(world, e);
    racks::server_init(world, e);
    traps::server_init(world, e);
    elevator::server_init(world, e);
    quarry::server_init(world, e);
    quarry::survey::crater_server_init(world, e);
    excavator::server_init(world, e);
    coaling_tower::init_shared(world, e);
    boat_station::server_init(world, e);
    if world.get_resource::<crate::stability::LoadingSave>().is_none() {
        steering_wheel::server_init(world, e);
    }
    sail::server_init(world, e);
    sam::server_init(world, e);
    turrets::server_init(world, e);
    small::beehive::server_init(world, e);
    small::legacy_shelter::server_init(world, e);
}

/// `rsf.call` of a trap or mailbox method (`+rsf.scenario`; `first`: the first argument's tagged
/// entity); the reply, empty for a void method.
pub fn scenario_call(world: &mut World, e: Entity, method: &str, args: &[String], first: Option<Entity>) -> Option<String> {
    traps::scenario::call(world, e, method, args, first)
        .or_else(|| mailbox::scenario::call(world, e, method, args, first))
        .or_else(|| quarry::scenario::call(world, e, method, args))
        .or_else(|| electric::cctv_scenario::call(world, e, method, args, first))
}

/// `rsf.call <tag> <RPC method> <player>[|body]` (the last resort, `scenario::rpc_arg`): a
/// family's RPC handler without its `RPC_Server` conditions, as vanilla's reflection call runs it.
pub fn scenario_rpc(world: &mut World, e: Entity, method: &str, player: Entity, args: &[u8]) -> bool {
    let Some(decl) = crate::rpc_surface::dispatch::decl_for(world, e, ctx::pooled(world, method)) else { return false };
    let Some(run) = handler(decl.key) else { return false };
    run(world, &Rpc { player, target: e, key: decl.key, args }).is_ok()
}

/// `rsf.give <tag> <item> <n> [to]` into a mailbox (`to` = `input`: its InputContainer), a shop
/// or a storage.
pub fn scenario_give(world: &mut World, e: Entity, item: &str, n: i32, to: &str) -> bool {
    mailbox::scenario::give(world, e, item, n, to).unwrap_or_else(|| display::vending_scenario::give(world, e, item, n))
}

/// The families' part of `Save` (network or disk).
pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    electric::save(world, e, info, msg);
    signs::save(world, e, info, msg);
    media::save(world, e, info, msg);
    games::save(world, e, info, msg);
    market::save(world, e, info, msg);
    rentable::save(world, e, info, msg);
    farm::save(world, e, info, msg);
    display::save(world, e, info, msg);
    racks::save(world, e, info, msg);
    traps::save(world, e, info, msg);
    mailbox::save(world, e, msg);
    quarry::save(world, e, info, msg);
    excavator::save(world, e, info, msg);
    coaling_tower::save(world, e, msg);
    elevator::save(world, e, msg);
    car_lift::save(world, e, msg);
    small::beehive::save(world, e, info, msg);
    small::legacy_shelter::save(world, e, msg);
    small_engine::save(world, e, msg);
}

/// A client RPC on a world or held entity; `false` when no family ports it.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    let Some(decl) = crate::rpc_surface::dispatch::decl_for(world, target, msg.name_id) else {
        return Ok(false);
    };
    let Some(run) = handler(decl.key) else {
        return Ok(false);
    };
    if !crate::rpc_surface::dispatch::conditions(world, player, target, decl, msg)? {
        return Ok(true);
    }
    let rpc = Rpc { player, target, key: decl.key, args: &msg.args };
    run(world, &rpc)?;
    Ok(true)
}
