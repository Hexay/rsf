//! Small `Construction` members (Construction.cs:581-592, 632-642, 688-695). Breadth pass:
//! unwired; `building::{placement, socket}` hold the live placement.

use super::socket_def::Socket;

/// port: Construction.TargetIsInteractable — no target entity, or a non-block: true; a block's
/// `Interactable()` otherwise (`block_interactable`: `None` = not a BuildingBlock).
#[crate::probe::hit]
pub fn target_is_interactable(has_entity: bool, block_interactable: Option<bool>) -> bool {
    if !has_entity {
        return true;
    }
    block_interactable.unwrap_or(true)
}

/// port: Construction.FindMaleSockets — `allSockets` that are male, not dummy, and pass
/// `TestTarget` (`test_target` per socket index), in order.
#[crate::probe::hit]
pub fn find_male_sockets(all_sockets: &[Socket], test_target: impl Fn(usize) -> bool) -> Vec<usize> {
    all_sockets
        .iter()
        .enumerate()
        .filter(|(i, s)| s.male && !s.male_dummy && test_target(*i))
        .map(|(i, _)| i)
        .collect()
}

/// port: Construction.HasAlternativeLOSChecks — both toggles on and at least one position.
#[crate::probe::hit]
pub fn has_alternative_los_checks(enabled: bool, checks: bool, positions: Option<usize>) -> bool {
    enabled && checks && positions.is_some_and(|n| n != 0)
}
