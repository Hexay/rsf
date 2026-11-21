//! Growables and planters (their sim: `crate::farming`), mixing and cooking tables, chicken
//! coops and farm animals; research tables, repair benches, workbenches.

mod animal;
mod bench;
mod coop;
pub mod pins;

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
        "Workbench.RPC_TechTreeUnlock" => bench::tech_tree_unlock,
        "Workbench.RPC_OpenRecycleBin" => bench::open_recycle_bin,
        "Workbench.RPC_BeginExperiment" => bench::begin_experiment,
        "ResearchTable.DoResearch" => bench::do_research,
        "RepairBench.RepairItem" => bench::repair_item,
        "RepairBench.ChangeSkin" => bench::change_skin,
        "MixingTable.SVSwitch" => bench::mixing_switch,
        "MixingTable.SV_FillInventoryForRecipe" => bench::fill_for_recipe,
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
    /// `Workbench.ExperimentComplete`
    ExperimentComplete,
    /// `ResearchTable.ResearchAttemptFinished`
    ResearchFinished,
    /// `GrowableEntity.RunUpdate`
    RunUpdate,
    /// `PlanterBox.CalculateRainFactor`
    RainFactor,
    /// `PlanterBoxStatic.CreateStaticPlants`
    CreateStaticPlants,
}

impl Timer {
    pub const ALL: [Self; 5] = [Self::ClearPetted, Self::HappinessTick, Self::CoopSunCheck, Self::ExperimentComplete, Self::ResearchFinished];

    /// The growables' timers stay on ours' clock (crate::farming).
    pub fn method(self) -> Option<&'static str> {
        Some(match self {
            Self::ClearPetted => "FarmableAnimal.ClearPettedFlag",
            Self::HappinessTick => "FarmableAnimal.QueueHappinessTick",
            Self::CoopSunCheck => "ChickenCoop.ScheduleWorkQueue",
            Self::ExperimentComplete => "Workbench.ExperimentComplete",
            Self::ResearchFinished => "ResearchTable.ResearchAttemptFinished",
            Self::RunUpdate | Self::RainFactor | Self::CreateStaticPlants => return None,
        })
    }
}

fn timer(t: Timer) -> super::Timer {
    super::Timer::Farm(t)
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::ClearPetted => coop::clear_petted(world, e),
        Timer::HappinessTick => animal::queue_happiness_tick(world, e),
        Timer::CoopSunCheck => coop::schedule_work_queue(world, e),
        Timer::ExperimentComplete => bench::experiment_complete(world, e),
        Timer::ResearchFinished => bench::research_finished(world, e),
        Timer::RunUpdate => crate::farming::run_update(world, e),
        Timer::RainFactor => crate::farming::rain_factor(world, e),
        Timer::CreateStaticPlants => crate::farming::static_planter::create_static_plants(world, e),
    }
}

pub fn server_init(world: &mut World, e: Entity) {
    coop::server_init(world, e);
    animal::server_init(world, e);
    crate::farming::server_init(world, e);
}

pub fn save(world: &World, e: Entity, info: SaveInfo, msg: &mut ProtoEntity) {
    animal::save(world, e, msg);
    crate::farming::save::save(world, e, info, msg);
}
