//! Voice packets: Oxide's OnPlayerVoice, then the relay to players within range.

use bevy_ecs::prelude::*;
use rsf_net::{MessageType, NetReader, VoiceDataS2C};

use crate::entity::groups::SubscriberIndex;
use crate::entity::player::Player;
use crate::entity::{Networkable, Transform};
use crate::net::{ConnId, Outbox, Priority, SendInfo, SendMethod};

/// `ConVar.Server.maxpacketsize_voicedata`.
const MAX_VOICE_BYTES: usize = 8096;
/// `BasePlayer.OnReceivedVoice`'s range; `ConVar.Voice.voiceRangeBoostAmount` is added with
/// `PlayerFlags.VoiceRangeBoost`.
const VOICE_RANGE: f32 = 100.0;
const VOICE_RANGE_BOOST: f32 = 50.0;
const VOICE_RANGE_BOOST_FLAG: i32 = 0x80_0000;

/// port: ServerMgr.OnPlayerVoice — the sender's `BytesSegmentWithSize(1 MiB)`, up to
/// `maxpacketsize_voicedata`, to `BasePlayer.OnReceivedVoice` (Oxide's OnPlayerVoice first:
/// non-null drops it).
#[crate::probe::hit]
pub fn on_player_voice(world: &mut World, conn: ConnId, data: &[u8]) {
    let Some(&player) = world.resource::<SubscriberIndex>().0.get(&conn) else { return };
    let Ok(bytes) = NetReader::packet(data, MessageType::VoiceData).and_then(|mut r| bytes_segment_with_size(&mut r, 1 << 20)) else { return };
    if bytes.len() > MAX_VOICE_BYTES || crate::plugins::player_hooks::player_voice(world, player, &bytes) {
        return;
    }
    received_voice(world, player, bytes);
}

/// port: NetRead.BytesSegmentWithSize — a length over `max` or past the end reads as empty (the
/// relay still runs); only a missing length is an error.
#[crate::probe::hit]
fn bytes_segment_with_size(r: &mut NetReader<'_>, max: u32) -> rsf_net::NetResult<Vec<u8>> {
    let len = r.u32()?;
    if len == 0 || len > max || len as usize > r.remaining() {
        return Ok(Vec::new());
    }
    r.take(len as usize).map(<[u8]>::to_vec)
}

/// port: BasePlayer.OnReceivedVoice —`VoiceData(net.ID, data)` at Immediate priority to every
/// connection within range (`GetConnectionsWithin(pos, range, includeInvisPlayers: true)`, the
/// speaker's own included), then NpcNoiseManager.OnVoiceChat. Not ported (none modelled):
/// spectators of players in range, invisible players, telephones.
#[crate::probe::hit]
pub fn received_voice(world: &mut World, player: Entity, data: Vec<u8>) {
    let (Some(p), Some(tf), Some(net)) = (world.get::<Player>(player), world.get::<Transform>(player), world.get::<Networkable>(player)) else {
        return;
    };
    let range = VOICE_RANGE + if p.flags & VOICE_RANGE_BOOST_FLAG != 0 { VOICE_RANGE_BOOST } else { 0.0 };
    let (pos, entity) = (tf.position, net.id.0);
    let mut to = connections_within(world, pos, range);
    crate::deployable::electric::computer::add_remote_voice_listeners(world, &mut to, pos, range);
    let Some(bytes) = crate::net::encode(&VoiceDataS2C { entity, data }) else { return };
    let info = SendInfo { method: SendMethod::Reliable, priority: Priority::Immediate, channel: 0 };
    world.resource_mut::<Outbox>().broadcast(to, &bytes, info);
    crate::animal::brain::hazards::on_voice_chat(world, player);
}

/// port: BaseNetworkable.GetConnectionsWithin — players in the grid's cells (NPCs excluded), by
/// centre distance, that have a connection; each connection once.
#[crate::probe::hit]
fn connections_within(world: &mut World, pos: crate::math::Vec3, range: f32) -> Vec<ConnId> {
    let mut out = Vec::new();
    for e in crate::entity::player_grid::players_in_grid(world, pos.into(), range) {
        let (Some(p), Some(tf)) = (world.get::<Player>(e), world.get::<Transform>(e)) else { continue };
        let (dx, dy, dz) = (tf.position.x - pos.x, tf.position.y - pos.y, tf.position.z - pos.z);
        if dx * dx + dy * dy + dz * dz > range * range {
            continue;
        }
        if let Some(c) = p.owner.filter(|c| !out.contains(c)) {
            out.push(c);
        }
    }
    out
}
