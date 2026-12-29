//! Growables and planters (their sim: `crate::farming`), mixing and cooking tables, chicken
//! coops and farm animals; research tables, repair benches, workbenches.

mod animal;
pub(crate) mod bench;
mod coop;
pub mod coop_hatch;
mod mixing;
mod mixing_fill;
pub(crate) mod mixing_slots;
pub mod pins;
pub(crate) mod repair_bench;
pub mod workbench_bonus;
pub mod workbench_port;
pub mod workbench_upgrades;
pub mod workbench_vector;

/// Classes whose raw fields these modules read (`PrefabInfo::io`).
pub const RAW_FIELD_TYPES: [&str; 5] = ["RepairBench", "MixingTable", "CookingWorkbench", "Recycler", "ChickenCoop"];

use crate::farming::rpc as growable;

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

use super::Handler;
use crate::entity::save::SaveInfo;

pub fn handler(key: &str) -> Option<Handler> {
    Some(match key {
        "GrowableEntity.RPC_PickFruit"
        | "GrowableEntity.RPC_EatFruit"
        | "GrowableEntity.RPC_PickFruitAll"
        | "GrowableEntity.RPC_TakeClone"
        | "GrowableEntity.RPC_TakeCloneAll"
        | "GrowableEntity.RPC_RemoveDying"
        | "GrowableEntity.RPC_RemoveDyingAll" => growable::on_rpc,
        "PlanterBox.RPC_RequestSaturationUpdate" => growable::request_saturation,
        "ChickenCoop.RequestAnimalStats" => coop::request_animal_stats,
        "ChickenCoop.SubmitEggForHatching" => coop::submit_egg,
        "FarmableAnimal.RequestNameChange" => coop::request_name_change,
        "FarmableAnimal.ServerPetChicken" => coop::pet,
        "Workbench.RPC_OpenUpgradeInventory" => bench::open_upgrade_inventory,
        "Workbench.RPC_SendTechTreeMultiplier" => bench::send_tech_tree_multiplier,
        "Workbench.RPC_TechTreeUnlock" => crate::blueprints::tech_tree::unlock,
        "Workbench.RPC_OpenRecycleBin" => workbench_bonus::open_recycle_bin,
        "Workbench.RPC_BeginExperiment" => crate::blueprints::experiment::begin,
        "ResearchTable.DoResearch" => crate::blueprints::research::do_research,
        "RepairBench.RepairItem" => repair_bench::repair_item,
        "RepairBench.ChangeSkin" => repair_bench::change_skin,
        "Recycler.SVSwitch" => crate::io::recycler::sv_switch,
        "MixingTable.SVSwitch" => mixing::switch,
        "MixingTable.SV_FillInventoryForRecipe" => mixing_fill::fill_for_recipe,
        _ => return None,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    /// `FarmableAnimal.ClearPettedFlag`
    ClearPetted,
    /// `FarmableAnimal.QueueHappinessTick`
    HappinessTick,
    /// `ChickenCoop.ScheduleWorkQueue`
    CoopSunCheck,
    /// `ChickenCoop.CheckEggHatchState` (repeating 10 s)
    EggHatchCheck,
    /// `Workbench.ExperimentComplete`
    ExperimentComplete,
    /// `ResearchTable.ResearchAttemptFinished`
    ResearchFinished,
    /// `MixingTable.TickMix`
    MixTick,
    /// `Recycler.RecycleThink`
    RecycleThink,
    /// `GrowableEntity.RunUpdate`
    RunUpdate,
    /// `PlanterBox.CalculateRainFactor`
    RainFactor,
    /// `PlanterBoxStatic.CreateStaticPlants`
    CreateStaticPlants,
}

pub(crate) fn timer(t: Timer) -> super::Timer {
    super::Timer::Farm(t)
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::ClearPetted => coop::clear_petted(world, e),
        Timer::HappinessTick => animal::queue_happiness_tick(world, e),
        Timer::CoopSunCheck => coop::schedule_work_queue(world, e),
        Timer::EggHatchCheck => coop_hatch::check_egg_hatch_state(world, e),
        Timer::ExperimentComplete => crate::blueprints::experiment::complete(world, e),
        Timer::ResearchFinished => crate::blueprints::research::research_attempt_finished(world, e),
        Timer::MixTick => mixing::tick(world, e),
        Timer::RecycleThink => crate::io::recycler::recycle_think(world, e),
        Timer::RunUpdate => crate::farming::run_update(world, e),
        Timer::RainFactor => crate::farming::rain_factor(world, e),
        Timer::CreateStaticPlants => crate::farming::static_planter::create_static_plants(world, e),
    }
}

pub fn server_init(world: &mut World, e: Entity) {
    coop::server_init(world, e);
    animal::server_init(world, e);
    crate::farming::server_init(world, e);
    bench::workbench_server_init(world, e);
    crate::blueprints::research::server_init(world, e);
    mixing::server_init(world, e);
}

pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    animal::save(world, e, msg);
    coop::save(world, e, info, msg);
    crate::blueprints::research::save(world, e, info, msg);
    mixing::save(world, e, info, msg);
    crate::farming::save::save(world, e, info, msg);
}
