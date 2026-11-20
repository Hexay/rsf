//! The industrial network walk: `IOEntity.FindContainerSource` over industrial slots.

use crate::graph::{Io, IoType};
use crate::kind::Kind;

/// `IOEntity.ContainerInputOutput`: `storage` = the IIndustrialStorage node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContainerIo {
    pub storage: u64,
    pub slot_index: i32,
    pub max_stack_size: i32,
    pub parent_storage: i32,
    pub industrial_sibling_count: i32,
}

/// `is IIndustrialStorage` among the classes with industrial slots.
pub fn is_storage(k: &Kind) -> bool {
    matches!(k, Kind::Crafter | Kind::StorageAdaptor { .. } | Kind::Hopper)
}

/// port: IOEntity.FindContainerSource
#[allow(clippy::too_many_arguments)]
pub fn find_container_source(io: &Io, id: u64, found: &mut Vec<ContainerIo>, depth: i32, input: bool, ignore: &mut Vec<u64>, parent_id: i32, stack_size: i32) {
    if depth <= 0 || found.len() >= 32 {
        return;
    }
    let n = io.n(id);
    let slots = if input { &n.inputs } else { &n.outputs };
    let divisor = if input { 1 } else { n.outputs.iter().filter(|s| s.ty == IoType::Industrial).count() as i32 };
    let mut added = Vec::new();
    for (k, s) in slots.iter().enumerate() {
        if s.ty != IoType::Industrial {
            continue;
        }
        let Some(far) = io.connected(id, k, input).filter(|f| !ignore.contains(f)) else { continue };
        let kind = &io.n(far).kind;
        let mut index = -1;
        if is_storage(kind) {
            if found.iter().filter(|c| c.storage == far).count() < 2 {
                found.push(ContainerIo { storage: far, slot_index: s.connected_to_slot, parent_storage: parent_id, max_stack_size: stack_size / divisor, industrial_sibling_count: 0 });
                index = found.len() as i32 - 1;
                added.push(found.len() - 1);
            }
        } else {
            ignore.push(far);
        }
        if (!is_storage(kind) || matches!(kind, Kind::StorageAdaptor { .. })) && !matches!(kind, Kind::Conveyor(_)) {
            find_container_source(io, far, found, depth - 1, input, ignore, if index == -1 { parent_id } else { index }, stack_size / divisor);
        }
    }
    let count = added.len() as i32;
    for k in added {
        found[k].industrial_sibling_count = count;
    }
}
