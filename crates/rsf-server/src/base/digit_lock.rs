//! DigitSendCodeLock: a code lock that shows others how many digits its user has typed.

use std::ops::Range;

use bevy_ecs::prelude::*;

use crate::deployable::ctx::{ReadOr, Rpc};
use crate::entity::rpc_server::RpcError;
use crate::entity::sync_vars::{self, NetOnly};

/// `digitsInputted` (id 0), an Int32 outside the auto-saved vars.
fn layout(b: &[u8]) -> Option<Vec<Range<usize>>> {
    (b.len() == 4).then(|| std::iter::once(0..4).collect())
}

/// port: DigitSendCodeLock.OnDigitEntered — 0 to 4 digits; the sync var is queued on a change only.
#[crate::probe::hit]
pub fn on_digit_entered(world: &mut World, rpc: &Rpc) -> Result<(), RpcError> {
    let n = i32::from(rpc.read().i16().or_kick(rpc)?);
    if !(0..=4).contains(&n) || digits(world, rpc.target) == n {
        return Ok(());
    }
    world.entity_mut(rpc.target).insert(NetOnly(n.to_le_bytes().to_vec()));
    sync_vars::queue(world, rpc.target, 0, layout);
    Ok(())
}

/// `digitsInputted`, 0 until a digit came.
pub fn digits(world: &World, lock: Entity) -> i32 {
    world.get::<NetOnly>(lock).and_then(|n| n.0.as_slice().try_into().ok()).map_or(0, i32::from_le_bytes)
}
