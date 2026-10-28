//! Session extraction and StringPool names, shared by the capdiff binary and tools/replay.

pub mod names;
pub mod session;

/// `BaseEntity.Signal.PhysImpact`.
pub const PHYS_IMPACT: i32 = 13;

/// `SignalFromServerEx` args: (signal, its string argument).
pub fn signal_args(args: &[u8]) -> Option<(i32, &str)> {
    let signal = i32::from_le_bytes(args.get(..4)?.try_into().ok()?);
    let len = u32::from_le_bytes(args.get(4..8)?.try_into().ok()?) as usize;
    Some((signal, std::str::from_utf8(args.get(8..8 + len)?).ok()?))
}
