//! The weaver's `[Sync]` plumbing the Gen2 animals share: `SyncVarNetWrite` encodings, the
//! `NetRead` reader, the base classes' declarations (the host's) and `AutoSaveSyncVars`' buffer.
//! Encodings as rsf-deploy's signs port: string = u32 length + UTF-8, entity ref = u64 id.

use crate::math::V3;

/// `NetRead`; `None` = the read threw (the var keeps its value, `Debug.LogException`).
pub trait SyncRead {
    fn bool(&mut self) -> Option<bool>;
    fn int32(&mut self) -> Option<i32>;
    /// `NetRead.String()`.
    fn string(&mut self) -> Option<String>;
    /// `EntityRef<T>` (its uid).
    fn entity_id(&mut self) -> Option<u64>;
    fn vector3(&mut self) -> Option<V3>;
}

/// The base class's declarations a weaver override falls through to (`base.WriteSyncVar` …), and
/// the `ConVar.Global.developer > 2` trace line.
pub trait SyncBase {
    fn developer(&self) -> i32;
    /// `Debug.Log`.
    fn debug_log(&mut self, message: &str);
    /// `net.ID` (its `ToString()`).
    fn net_id(&self) -> u64;
    fn base_write_sync_var(&mut self, id: u8, out: &mut Vec<u8>) -> bool;
    fn base_on_sync_var(&mut self, id: u8, r: &mut dyn SyncRead, from_auto_save: bool) -> bool;
    fn base_write_autosave(&mut self, out: &mut Vec<u8>);
    fn base_read_autosave(&mut self, r: &mut dyn SyncRead);
    fn base_reset_sync_vars(&mut self);
    fn base_should_invalidate_cache(&self, id: u8) -> bool;
    /// `Debug.LogException` of a failed read.
    fn log_exception(&mut self, var: &str);
}

/// The `developer > 2` line each `WriteSyncVar` case logs first.
pub fn trace_write(env: &mut impl SyncBase, var: &str) {
    if env.developer() > 2 {
        let id = env.net_id();
        env.debug_log(&format!("SyncVar Writing: {var} for {id}"));
    }
}

pub fn write_bool(out: &mut Vec<u8>, v: bool) {
    out.push(u8::from(v));
}

pub fn write_i32(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub fn write_string(out: &mut Vec<u8>, v: Option<&str>) {
    let b = v.unwrap_or_default().as_bytes();
    out.extend_from_slice(&(b.len() as u32).to_le_bytes());
    out.extend_from_slice(b);
}

/// An `EntityRef`'s uid (`NetworkableId.EmptyId` = 0 when unset).
pub fn write_entity(out: &mut Vec<u8>, v: Option<u64>) {
    out.extend_from_slice(&v.unwrap_or(0).to_le_bytes());
}

pub fn write_vector3(out: &mut Vec<u8>, v: V3) {
    v.iter().for_each(|c| out.extend_from_slice(&c.to_le_bytes()));
}

/// A read into `field` (`None`: logged and left).
pub fn read_into<T>(env: &mut impl SyncBase, var: &str, v: Option<T>, field: &mut T) -> bool {
    match v {
        Some(v) => {
            *field = v;
            true
        }
        None => {
            env.log_exception(var);
            false
        }
    }
}

/// `AutoSaveSyncVars`' tail: the written vars into `_autosaveBuffer` (`buffer`, replaced by a
/// fresh one only when too short, so a shorter write keeps the old tail), which becomes
/// `baseEntity.syncVars` whole.
// TODO(exact): `_autosaveBufferPool.Rent(n)` may hand a longer array than n (rsf-deploy assumes exact).
pub fn autosave_buffer(written: &[u8], buffer: &mut Vec<u8>) -> Vec<u8> {
    if buffer.len() < written.len() {
        *buffer = vec![0; written.len()];
    }
    buffer[..written.len()].copy_from_slice(written);
    buffer.clone()
}

/// `AutoLoadSyncVars`: reads only when the save carries `baseEntity.syncVars`; always true.
pub fn auto_load(has_sync_vars: bool, read: impl FnOnce()) -> bool {
    if has_sync_vars {
        read();
    }
    true
}
