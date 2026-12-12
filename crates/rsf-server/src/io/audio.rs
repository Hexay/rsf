//! Host side of the speaker link (`rsf_io::audio`): its `ClientRPC`s, Save and Load parts.

use bevy_ecs::prelude::*;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{AudioEntity, ConnectedSpeaker, Entity as ProtoEntity};

use super::IoState;
use crate::deployable::ctx::{self, Args};
use crate::deployable::electric::controls::AvSettings;
use crate::persist::load::SavedRecord;

/// The graph's `Client_PlayAudioFrom` / `Client_StopPlayingAudio` calls, in call order.
pub fn send(world: &mut World, rpcs: Vec<(u64, &'static str, u64)>) {
    for (id, name, arg) in rpcs {
        if let Some(e) = world.resource::<IoState>().ents.get(&id).copied() {
            ctx::rpc_group(world, e, name, Args::new().u64(arg));
        }
    }
}

fn listener(world: &World, e: Entity) -> Option<bool> {
    if ctx::is(world, e, "AudioVisualisationEntity") {
        Some(true)
    } else {
        ctx::is(world, e, "ConnectedSpeaker").then_some(false)
    }
}

/// The speaker or visualiser's Load (restored entities only).
pub fn load(world: &mut World, e: Entity, id: u64) {
    let Some(visualiser) = listener(world, e) else { return };
    if world.get::<SavedRecord>(e).is_none() {
        return;
    }
    if visualiser { visualiser_load(world, e, id) } else { speaker_load(world, e, id) }
}

fn load_link(world: &mut World, e: Entity, id: u64) {
    let link = world.get::<SavedRecord>(e).and_then(|r| r.0.connected_speaker.as_ref()).map_or(0, |c| c.connected_to.0);
    if link != 0 {
        world.resource_mut::<IoState>().io.audio.links.insert(id, link);
    }
}

/// port: ConnectedSpeaker.Load
#[crate::probe::hit]
fn speaker_load(world: &mut World, e: Entity, id: u64) {
    load_link(world, e, id);
}

/// port: AudioVisualisationEntity.Load
#[crate::probe::hit]
fn visualiser_load(world: &mut World, e: Entity, id: u64) {
    let settings = world.get::<SavedRecord>(e).and_then(|r| r.0.audio_entity.as_ref()).map(|a| AvSettings([a.colour_mode, a.volume_range, a.speed, a.gradient]));
    if let Some(s) = settings {
        world.entity_mut(e).insert(s);
    }
    load_link(world, e, id);
}

/// The speaker or visualiser's Save.
pub fn save(world: &World, e: Entity, id: u64, msg: &mut ProtoEntity) {
    let Some(visualiser) = listener(world, e) else { return };
    if visualiser { visualiser_save(world, e, id, msg) } else { speaker_save(world, id, msg) }
}

fn save_link(world: &World, id: u64, msg: &mut ProtoEntity) {
    let link = world.get_resource::<IoState>().and_then(|s| s.io.audio.links.get(&id).copied()).unwrap_or(0);
    msg.connected_speaker = Some(Box::new(ConnectedSpeaker { connected_to: NetworkableId(link) }));
}

/// port: ConnectedSpeaker.Save
#[crate::probe::hit]
fn speaker_save(world: &World, id: u64, msg: &mut ProtoEntity) {
    save_link(world, id, msg);
}

/// port: AudioVisualisationEntity.Save
#[crate::probe::hit]
fn visualiser_save(world: &World, e: Entity, id: u64, msg: &mut ProtoEntity) {
    save_link(world, id, msg);
    let [colour_mode, volume_range, speed, gradient] = world.get::<AvSettings>(e).copied().unwrap_or_default().0;
    msg.audio_entity = Some(Box::new(AudioEntity { colour_mode, volume_range, speed, gradient }));
}
