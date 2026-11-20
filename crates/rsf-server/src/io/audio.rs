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

/// port: AudioVisualisationEntity.Load
/// port: ConnectedSpeaker.Load
#[crate::probe::hit]
pub fn load(world: &mut World, e: Entity, id: u64) {
    let Some(visualiser) = listener(world, e) else { return };
    let Some(rec) = world.get::<SavedRecord>(e) else { return };
    let link = rec.0.connected_speaker.as_ref().map_or(0, |c| c.connected_to.0);
    let settings = rec.0.audio_entity.as_ref().filter(|_| visualiser).map(|a| AvSettings([a.colour_mode, a.volume_range, a.speed, a.gradient]));
    if let Some(s) = settings {
        world.entity_mut(e).insert(s);
    }
    if link != 0 {
        world.resource_mut::<IoState>().io.audio.links.insert(id, link);
    }
}

/// port: AudioVisualisationEntity.Save
/// port: ConnectedSpeaker.Save
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, id: u64, msg: &mut ProtoEntity) {
    let Some(visualiser) = listener(world, e) else { return };
    let link = world.get_resource::<IoState>().and_then(|s| s.io.audio.links.get(&id).copied()).unwrap_or(0);
    msg.connected_speaker = Some(Box::new(ConnectedSpeaker { connected_to: NetworkableId(link) }));
    if visualiser {
        let [colour_mode, volume_range, speed, gradient] = world.get::<AvSettings>(e).copied().unwrap_or_default().0;
        msg.audio_entity = Some(Box::new(AudioEntity { colour_mode, volume_range, speed, gradient }));
    }
}
