//! Disk-only `Save` fields of IO classes whose setters are not ported: the loaded value, else the
//! prefab's. `SavedRecord` is gone after `post_load`, so `load` keeps them as components. Also
//! ContainerIOEntity's `PostServerLoad`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{CommandBlock, Entity as ProtoEntity, OilSwitchBroadcast};

use crate::deployable::ctx;

/// `CommandBlock.currentCommand` / `lastPlayerID` from a loaded record.
#[derive(Component, Debug, Clone)]
pub struct LoadedCommand(CommandBlock);

/// `OilSwitchBroadcast.OilOutputMultiplier` from a loaded record.
#[derive(Component, Debug, Clone, Copy)]
pub struct LoadedOilMultiplier(f32);

fn field<'a>(world: &'a World, e: Entity, name: &str) -> Option<&'a serde_json::Value> {
    ctx::prefab(world, e)?.io.as_ref()?.get(name)
}

/// port: CommandBlock.Load
/// port: OilSwitchBroadcast.Load
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, disk: &ProtoEntity) {
    if let Some(c) = disk.command_block.as_deref() {
        world.entity_mut(e).insert(LoadedCommand(c.clone()));
    }
    if let Some(o) = disk.oilswitch_broadcast.as_ref() {
        world.entity_mut(e).insert(LoadedOilMultiplier(o.oil_output_multiplier));
    }
}

/// port: ContainerIOEntity.PostServerLoad — Open off (an update if it was set). The inventory's
/// `GiveUID` is the loader's (`persist::load::register_uids`). Not on a replay's live snapshot.
#[crate::probe::hit]
pub fn post_server_load(world: &mut World, e: Entity) {
    if ctx::is(world, e, "ContainerIOEntity") && !crate::persist::live_snapshot(world) {
        ctx::set(world, e, crate::base::flags::OPEN, false);
    }
}

/// port: CommandBlock.Save — forDisk: `currentCommand`, `lastPlayerID` (SERVER_SetCommand not ported).
/// port: OilSwitchBroadcast.Save — forDisk: `OilOutputMultiplier`.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let Some(p) = ctx::prefab(world, e) else { return };
    if p.is("CommandBlock") {
        let loaded = world.get::<LoadedCommand>(e).map(|c| c.0.clone());
        let prefab = || CommandBlock {
            current_command: Some(field(world, e, "currentCommand").and_then(|v| v.as_str()).unwrap_or("").to_owned()),
            last_player_id: 0,
        };
        msg.command_block = Some(Box::new(loaded.unwrap_or_else(prefab)));
    } else if p.is("OilSwitchBroadcast") {
        let loaded = world.get::<LoadedOilMultiplier>(e).map(|o| o.0);
        let prefab = || field(world, e, "OilOutputMultiplier").and_then(|v| v.as_f64()).unwrap_or(1.0) as f32;
        let oil_output_multiplier = loaded.unwrap_or_else(prefab);
        msg.oilswitch_broadcast = Some(Box::new(OilSwitchBroadcast { oil_output_multiplier }));
    }
}
