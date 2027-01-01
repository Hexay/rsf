//! The lockstep invokes spawn groups, puzzle resets, boats and their NPCs own.

use bevy_ecs::prelude::*;

use super::{DungeonIndex, GroupSender, SpawnGroups, boat, boat_ai, chatter, puzzle, puzzle_tick, spawn};

pub(super) const INIT_SPAWN_GROUPS: &str = "ProceduralDynamicDungeon.InitSpawnGroups";

/// Runs the invoke's action when it is a spawn group's or puzzle reset's.
pub fn run(world: &mut World, method: &str, sender: Entity) -> bool {
    match method {
        "SpawnGroup.SpawnInitial" | "NPCSpawner.SpawnInitial" => {
            if let Some(GroupSender(i)) = world.get::<GroupSender>(sender).copied() {
                spawn::spawn_initial(world, i);
            }
        }
        crate::deep_sea_nav::LATE_SPAWN => crate::deep_sea_nav::late_spawn(world, sender),
        crate::deep_sea_nav::GENERATE_NAV_MESH => crate::deep_sea_nav::generate_nav_mesh(world, sender),
        "PuzzleReset.ResetTick" => puzzle_tick::reset_tick(world, sender),
        "PuzzleReset.RespawnGroups" => puzzle::respawn_groups(world, sender),
        "ElectricGenerator.ForcePuzzleReset" => puzzle::force_reset(world, sender),
        "LootFill.DelayFill" => crate::loot::fill::delay_fill(world, sender),
        "BoatAI.SetupInternal" => boat::setup_internal(world, sender),
        "BaseVehicle.AIDriverUpdateLoop" => boat_ai::driver_update_loop(world, sender),
        "BoatAI.TargetCheck" => {
            if let Some(b) = world.get::<boat::BoatAi>(sender).map(|a| a.boat) {
                boat_ai::target::target_check(world, b);
            }
        }
        super::junk_water::ENQUEUE => super::junk_water::enqueue_near_players_check(world, sender),
        super::junk_water::UPDATE_MOVEMENT => super::junk_water::update_movement_fixed_tick(world, sender),
        "ScientistNPC.PlayRadioChatter"=> chatter::play_radio_chatter(world, sender),
        "ScientistNPC.IdleCheck" => chatter::idle_check(world, sender),
        crate::npc::brain::TICK_MOVEMENT => crate::npc::brain::tick_movement(world, sender),
        crate::npc::brain::TRIGGER_DOWN => crate::npc::brain::trigger_down(world, sender),
        crate::npc::brain::STRIKE => crate::npc::brain::strike(world, sender),
        crate::npc::brain::SERVER_THINK => crate::npc::brain::server_think(world, sender),
        "NPCPlayer.EquipTest" => crate::npc::equip::equip_weapon(world, sender),
        "HumanNPC.LightCheck" => crate::npc::equip::light_check(world, sender),
        INIT_SPAWN_GROUPS => {
            if let Some(DungeonIndex(i)) = world.get::<DungeonIndex>(sender).copied() {
                init_spawn_groups(world, i);
            }
        }
        crate::populate::junkpile::KILL_ME => crate::populate::junkpile::kill_me(world, sender),
        _ => return super::junk_sink::run_method(world, sender, method),
    }
    true
}

#[crate::probe::hit]
/// port: ProceduralDynamicDungeon.InitSpawnGroups — every cell's groups but the entrance's (20 m).
fn init_spawn_groups(world: &mut World, i: usize) {
    let d = world.resource::<SpawnGroups>().dungeons[i].clone();
    for (at, groups) in &d.cells {
        let near = d.entrance.is_some_and(|e| {
            let (x, y, z) = (e.x - at.x, e.y - at.y, e.z - at.z);
            (x * x + y * y + z * z).sqrt() < 20.0
        });
        if !near {
            groups.iter().for_each(|&g| spawn::spawn_tick(world, g));
        }
    }
}
