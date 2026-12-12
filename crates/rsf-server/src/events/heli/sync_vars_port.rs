//! PatrolHelicopter's one sync var, `FleeMarkerId` (id 0), and its autosave write. Breadth pass:
//! unwired; ours keeps no flee marker (HELI.md § Ported).

/// `NetWrite.UInt64` = `WriteUnmanaged`: the value's bytes, little-endian on x86.
fn write_entity_id(writer: &mut Vec<u8>, id: u64) {
    writer.extend_from_slice(&id.to_le_bytes());
}

/// port: PatrolHelicopter.WriteSyncVar — id 0 writes `__sync_FleeMarkerId` (WriteObject →
/// EntityID); any other id is the base's (none: false). The developer log is not ported.
#[crate::probe::hit]
pub fn write_sync_var(id: u8, flee_marker_id: u64, writer: &mut Vec<u8>) -> bool {
    if id == 0 {
        write_entity_id(writer, flee_marker_id);
        return true;
    }
    false
}

/// port: PatrolHelicopter.WriteAutoSaveSyncVars — the base's (nothing), then var 0.
#[crate::probe::hit]
pub fn write_auto_save_sync_vars(flee_marker_id: u64, writer: &mut Vec<u8>) {
    write_sync_var(0, flee_marker_id, writer);
}

/// port: PatrolHelicopter.AutoSaveSyncVars — `save.msg.baseEntity.syncVars`: the autosave
/// buffer's bytes (the pooled buffer may be longer; the proto keeps the written length).
#[crate::probe::hit]
pub fn auto_save_sync_vars(flee_marker_id: u64) -> Vec<u8> {
    let mut w = Vec::new();
    write_auto_save_sync_vars(flee_marker_id, &mut w);
    // TODO(exact): `syncVars = array` assigns the rented buffer itself, whose length can exceed item2
    w
}
