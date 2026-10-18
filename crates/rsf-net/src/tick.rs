//! C→S 155: a `PlayerTick` delta-encoded against the previous tick of the same connection
//! (BasePlayer.cs:15205-15230; the server's baseline starts as `new PlayerTick()`).

use rsf_proto::Limits;
use rsf_proto::generated::global::PlayerTick;

use crate::{MessageType, NetReader, NetResult, NetWriter};

/// Stateless half: decode/encode one tick against an explicit baseline.
pub struct Tick;

impl Tick {
    pub const TYPE: MessageType = MessageType::Tick;

    /// `read.ProtoDelta(lastReceivedTick)` under the RPC limits (ServerMgr.cs:252).
    pub fn decode(packet: &[u8], baseline: &PlayerTick) -> NetResult<PlayerTick> {
        NetReader::packet(packet, Self::TYPE)?.proto_delta(baseline, Limits::rpc())
    }

    /// The client's `ProtoDelta(tick, lastSentTick)`; `None` is the null `lastSentTick` of a
    /// session's first tick, which `WriteToStreamDelta` sends as a full `Serialize`
    /// (PlayerTick.cs:170-180; the real client's first tick in both 2026-10-18 captures).
    pub fn encode(tick: &PlayerTick, previous: Option<&PlayerTick>) -> NetResult<Vec<u8>> {
        NetWriter::new(Self::TYPE).finish_proto_delta(tick, previous)
    }
}

/// One connection's tick stream: both sides advance the baseline to every tick.
/// Gotcha: the server keeps `lastReceivedTick` across reconnects into the same sleeper (research/08 §5).
#[derive(Debug, Clone, Default)]
pub struct TickStream {
    pub baseline: PlayerTick,
    sent: bool,
}

impl TickStream {
    /// A decoder whose `lastReceivedTick` is left over from an earlier session.
    pub fn with_baseline(baseline: PlayerTick) -> Self {
        Self {
            baseline,
            sent: false,
        }
    }

    pub fn decode(&mut self, packet: &[u8]) -> NetResult<PlayerTick> {
        let t = Tick::decode(packet, &self.baseline)?;
        self.baseline = t.clone();
        Ok(t)
    }

    pub fn encode(&mut self, tick: &PlayerTick) -> NetResult<Vec<u8>> {
        let b = Tick::encode(tick, self.sent.then_some(&self.baseline))?;
        self.baseline = tick.clone();
        self.sent = true;
        Ok(b)
    }
}
