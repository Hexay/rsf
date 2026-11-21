//! Disk-only `Save` fields of IO classes whose setters are not ported: the loaded value, else the
//! prefab's. `SavedRecord` is gone after `post_load`, so loads keep them as components (the oil
//! switch's multiplier: on its node). Also ContainerIOEntity's `PostServerLoad`.

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;
use rsf_proto::generated::protobuf::{Entity as ProtoEntity, OilSwitchBroadcast};

use crate::deployable::ctx;
use crate::persist::load::SavedRecord;

/// The disk-only loads: CommandBlock's (`super::command_block`), SmartAlarm's.
pub fn load(world: &mut World, e: Entity, disk: &ProtoEntity) {
    super::command_block::load(world, e, disk);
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

/// SmartAlarm: [`crate::deployable::electric::alarm`]; CommandBlock: `super::command_block`.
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
    if let Kind::Device(rsf_io::device::Device::CommandBlock { .. }) = kind {
        super::command_block::save(world, e, msg);
    }
}
