//! Voice packets: read for Oxide's OnPlayerVoice; nothing is relayed yet.

use bevy_ecs::prelude::*;
use rsf_net::{MessageType, NetReader};

use crate::entity::groups::SubscriberIndex;
use crate::net::ConnId;

/// port: ServerMgr.OnPlayerVoice — the sender's `BytesSegmentWithSize(1 MiB)`, then the hook.
/// TODO `BasePlayer.OnReceivedVoice` (the relay to nearby players, `maxpacketsize_voicedata`).
#[crate::probe::hit]
pub fn on_player_voice(world: &mut World, conn: ConnId, data: &[u8]) {
    if !rsf_plugins::subscribed(rsf_plugins::Hook::OnPlayerVoice) {
        return;
    }
    let Some(&player) = world.resource::<SubscriberIndex>().0.get(&conn) else { return };
    let Ok(bytes) = NetReader::packet(data, MessageType::VoiceData).and_then(|mut r| r.bytes_with_size(1 << 20)) else { return };
    crate::plugins::player_hooks::player_voice(world, player, &bytes);
}
