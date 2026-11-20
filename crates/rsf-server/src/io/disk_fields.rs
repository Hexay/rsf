//! Disk-only `Save` fields of IO classes whose setters are not ported: the loaded value, else the
//! prefab's. `SavedRecord` is gone after `post_load`, so loads keep them as components (the oil
//! switch's multiplier: on its node). Also ContainerIOEntity's `PostServerLoad`.

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;
use rsf_proto::generated::protobuf::{CommandBlock, Entity as ProtoEntity, OilSwitchBroadcast};

use crate::deployable::ctx;
use crate::persist::load::SavedRecord;

/// `CommandBlock.currentCommand` / `lastPlayerID` from a loaded record.
#[derive(Component, Debug, Clone)]
pub struct LoadedCommand(CommandBlock);

fn field<'a>(world: &'a World, e: Entity, name: &str) -> Option<&'a serde_json::Value> {
    ctx::prefab(world, e)?.io.as_ref()?.get(name)
}

/// port: CommandBlock.Load
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, disk: &ProtoEntity) {
    if let Some(c) = disk.command_block.as_deref() {
        world.entity_mut(e).insert(LoadedCommand(c.clone()));
    }
    crate::deployable::electric::alarm::load(world, e, disk);
}

/// port: OilSwitchBroadcast.Load — the node's multiplier (rsf-io's broadcast sums it).
/// port: WheelSwitch.Load — SlidingProgressDoor.Load reads nothing back.
/// port: Sprinkler.Load
#[crate::probe::hit]
pub fn load_kind(world: &World, e: Entity, kind: &mut Kind) {
    let Some(r) = world.get::<SavedRecord>(e).map(|r| &r.0) else { return };
    match kind {
        Kind::OilSwitch { multiplier } => {
            if let Some(o) = r.oilswitch_broadcast.as_ref() {
                *multiplier = o.oil_output_multiplier;
            }
        }
        Kind::WheelSwitch(w) => {
            if let Some(s) = r.sphere_entity.as_ref() {
                w.rotate_progress = s.radius;
            }
        }
        Kind::Tank(x) => x.pressure = super::tank::saved_pressure(world, e),
        Kind::Sprinkler(s) => {
            if let Some(t) = r.sprinkler.as_ref().map(|s| s.current_fuel_type) {
                s.fuel_type = world.resource::<crate::truth::ItemDefinitions>().get(t).map(|d| d.shortname.clone());
            }
        }
        _ => {}
    }
}

/// port: ContainerIOEntity.PostServerLoad — Open off (an update if it was set). The inventory's
/// `GiveUID` is the loader's (`persist::load::register_uids`). Not on a replay's live snapshot
/// nor a vector's pre save (`live_save`).
#[crate::probe::hit]
pub fn post_server_load(world: &mut World, e: Entity) {
    let live = crate::persist::live_snapshot(world) || world.get_resource::<crate::gather::pins::SpawnPins>().is_some_and(|p| p.live_save);
    if ctx::is(world, e, "ContainerIOEntity") && !live {
        ctx::set(world, e, crate::base::flags::OPEN, false);
    }
}

/// SmartAlarm: [`crate::deployable::electric::alarm`].
/// port: CommandBlock.Save — forDisk: `currentCommand`, `lastPlayerID` (SERVER_SetCommand not ported).
/// port: OilSwitchBroadcast.Save — forDisk: `OilOutputMultiplier`.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, kind: &Kind, msg: &mut ProtoEntity) {
    if let Kind::OilSwitch { multiplier } = kind {
        msg.oilswitch_broadcast = Some(Box::new(OilSwitchBroadcast { oil_output_multiplier: *multiplier }));
        return;
    }
    if let Kind::Device(rsf_io::device::Device::SmartAlarm { .. }) = kind {
        let alarm = crate::deployable::electric::alarm::save(world.get(e));
        msg.smart_alarm = Some(Box::new(alarm));
        return;
    }
    if ctx::prefab(world, e).is_some_and(|p| p.is("CommandBlock")) {
        let loaded = world.get::<LoadedCommand>(e).map(|c| c.0.clone());
        let prefab = || CommandBlock {
            current_command: Some(field(world, e, "currentCommand").and_then(|v| v.as_str()).unwrap_or("").to_owned()),
            last_player_id: 0,
        };
        msg.command_block = Some(Box::new(loaded.unwrap_or_else(prefab)));
    }
}
