//! C→S 155: a `PlayerTick` delta-encoded against the previous tick of the same connection
//! (BasePlayer.cs:15205-15230; the baseline starts as `new PlayerTick()`).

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

    /// The client's `ProtoDelta(tick, previous)`. A null required sub-message in `previous`
    /// (the `new PlayerTick()` baseline) is diffed as empty [inferred: the client writer is not in
    /// the server build; C# would throw on it].
    pub fn encode(tick: &PlayerTick, previous: &PlayerTick) -> NetResult<Vec<u8>> {
        let w = NetWriter::new(Self::TYPE);
        if previous.input_state.is_some() && previous.model_state.is_some() {
            return w.finish_proto_delta(tick, previous);
        }
        let mut prev = previous.clone();
        prev.input_state.get_or_insert_with(Default::default);
        prev.model_state.get_or_insert_with(Default::default);
        w.finish_proto_delta(tick, &prev)
    }
}

/// One connection's tick stream: both sides advance the baseline to every tick.
/// Gotcha: the server keeps `lastReceivedTick` across reconnects into the same sleeper (research/08 §5).
#[derive(Debug, Clone, Default)]
pub struct TickStream {
    pub baseline: PlayerTick,
}

impl TickStream {
    pub fn decode(&mut self, packet: &[u8]) -> NetResult<PlayerTick> {
        let t = Tick::decode(packet, &self.baseline)?;
        self.baseline = t.clone();
        Ok(t)
    }

    pub fn encode(&mut self, tick: &PlayerTick) -> NetResult<Vec<u8>> {
        let b = Tick::encode(tick, &self.baseline)?;
        self.baseline = tick.clone();
        Ok(b)
    }
}
