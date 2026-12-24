//! Livestock (`Rust.Ai.Gen2.LivestockAnimal`: cows, sheep and their young) beyond what every
//! `BaseNPC2` gets (`animal`): the unseen herd's pinned FSM decisions, overgrazed grass, the
//! stats panel, milking and leading. What is ported and what pinned: docs/server/ANIMALS.md
//! § Livestock.

use bevy_ecs::prelude::*;
use rsf_net::RpcMessage;

use crate::entity::rpc_server::RpcError;

pub mod age;
pub mod condition;
pub mod convars;
pub mod dung;
pub mod familiarity;
mod familiarity_fields;
pub mod feed;
pub mod genes;
mod grow;
pub mod herd;
pub mod husbandry;
pub mod init;
pub mod kick;
pub mod lead;
pub mod lifecycle;
pub mod milk;
pub mod overgrazed;
pub mod record;
pub mod save_pose;
pub mod spawn_env;
pub mod statics;
pub mod stats;
pub mod sync;
pub mod timers;
pub mod trust;
pub mod world_env;

/// A livestock animal's delayed calls (`Invoke::Livestock`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timer {
    /// The milk `PersistentTimer`'s `Fire` → `Cow.EnableMilking`.
    EnableMilking,
    /// The age `PersistentTimer`'s `Fire` → `OnAgeTimerElapsed`.
    Age,
    /// The dung `PersistentTimer`'s `Fire` → `DropDung`.
    Dung,
}

pub fn run_timer(world: &mut World, e: Entity, t: Timer) {
    match t {
        Timer::EnableMilking => milk::enable_milking(world, e),
        Timer::Age => age::fire(world, e),
        Timer::Dung => dung::fire(world, e),
    }
}

/// `LivestockAnimal.Load` (fromDisk) of a loaded record. A disk boot's runs after its load-time
/// ServerInit instead (`init::server_init`), as SaveRestore.Load spawns then loads each record.
pub fn load(world: &mut World, e: Entity, disk: &rsf_proto::generated::protobuf::Entity) {
    if !disk_boot(world) {
        load_record(world, e, disk, false);
    }
}

/// Whether the save loads from disk, not a running vanilla's snapshot (`SpawnPins.live_save`),
/// whose animals vanilla never ran the load-time ServerInit / Load(fromDisk) for.
pub(crate) fn disk_boot(world: &World) -> bool {
    !world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save)
}

/// `LivestockAnimal.Load`'s steps on `e`. `disk_boot`: ServerInit already joined the population and
/// started its timers, the saved dung timer replacing InitDung's (a live snapshot's dung runs on
/// its pinned restarts, `persist::clocks`).
pub(super) fn load_record(world: &mut World, e: Entity, disk: &rsf_proto::generated::protobuf::Entity, disk_boot: bool) {
    lifecycle::on_load(world, e, !disk_boot);
    if disk.livestock_animal.is_some() {
        age::load(world, e, disk);
        milk::load(world, e, disk);
        if disk_boot {
            dung::load(world, e, disk);
        }
        lead::load(world, e);
    }
}

/// The livestock RPCs; `false` when not one.
pub fn on_rpc(world: &mut World, player: Entity, target: Entity, msg: &RpcMessage) -> Result<bool, RpcError> {
    Ok(stats::on_rpc(world, player, target, msg)? || milk::on_rpc(world, player, target, msg)? || lead::on_rpc(world, player, target, msg)?)
}
