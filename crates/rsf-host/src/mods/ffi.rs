//! C ABI over [`ModRuntime`]. Called from Unity's main thread only; the mutex is uncontended and
//! exists so the global is sound, not for concurrency.
//!
//! Return convention: `>= 0` success, `-1` failure with the reason in `rsf_last_error`.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use super::runtime::rsf::mods::types::Vec3;
use super::runtime::{Damage, DamageOutcome, Entity, ModRuntime, Player};
use crate::commands::CommandRepr;
use crate::guard;

static RUNTIME: Mutex<Option<ModRuntime>> = Mutex::new(None);
static LAST_ERROR: Mutex<String> = Mutex::new(String::new());

/// Layout mirrored by `DamageOutcomeRepr` in `bridge/src/RsfHost.cs`.
#[repr(C)]
pub struct DamageOutcomeRepr {
    pub cancelled: u32,
    pub scale: f32,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic while holding the lock is already contained by `guard`; the data is still usable.
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn set_error(msg: impl Into<String>) -> i32 {
    *lock(&LAST_ERROR) = msg.into();
    -1
}

/// Runs `f`, turning a panic into `-1` + last error. AssertUnwindSafe is deliberate: after a
/// panic the runtime is reused the same way a poisoned lock is (see `lock`).
fn guarded(what: &str, f: impl FnOnce() -> i32) -> i32 {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|_| set_error(format!("panic in {what}")))
}

fn with_runtime(f: impl FnOnce(&mut ModRuntime) -> i32) -> i32 {
    let mut slot = lock(&RUNTIME);
    if slot.is_none() {
        match ModRuntime::new() {
            Ok(rt) => *slot = Some(rt),
            Err(err) => return set_error(format!("runtime init: {err:?}")),
        }
    }
    match slot.as_mut() {
        Some(rt) => f(rt),
        None => set_error("runtime unavailable"),
    }
}

/// # Safety
/// `ptr` must point to `len` readable bytes, or be null with `len == 0`.
unsafe fn utf8<'a>(ptr: *const u8, len: usize) -> Result<&'a str, i32> {
    if ptr.is_null() {
        return if len == 0 { Ok("") } else { Err(set_error("null string with non-zero length")) };
    }
    // SAFETY: caller contract above.
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    std::str::from_utf8(bytes).map_err(|e| set_error(format!("invalid utf-8: {e}")))
}

/// Loads a mod component; returns its slot index.
///
/// # Safety
/// `path_ptr`/`path_len` must describe a readable UTF-8 buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rsf_mod_load(path_ptr: *const u8, path_len: usize) -> i32 {
    // SAFETY: forwarded caller contract.
    let path = match unsafe { utf8(path_ptr, path_len) } {
        Ok(p) => PathBuf::from(p),
        Err(code) => return code,
    };
    guarded("rsf_mod_load", || {
        with_runtime(|rt| match rt.load(&path) {
            Ok(index) => i32::try_from(index).unwrap_or(i32::MAX),
            Err(err) => set_error(format!("load {}: {err:?}", path.display())),
        })
    })
}

/// Drops every mod and the runtime itself (stopping its epoch thread).
#[unsafe(no_mangle)]
pub extern "C" fn rsf_mods_shutdown() {
    guard((), || {
        if let Some(mut rt) = lock(&RUNTIME).take() {
            rt.unload_all();
        }
    });
}

/// 1 if the mod at `index` is faulted (its reason goes to `rsf_last_error`), 0 if healthy, -1 if no such mod.
#[unsafe(no_mangle)]
pub extern "C" fn rsf_mod_faulted(index: u32) -> i32 {
    guard(-1, || {
        let slot = lock(&RUNTIME);
        let Some(rt) = slot.as_ref() else { return -1 };
        match rt.fault(index as usize) {
            Some(reason) => {
                *lock(&LAST_ERROR) = reason.to_owned();
                1
            }
            None if (index as usize) < rt.mod_count() => 0,
            None => -1,
        }
    })
}

/// Copies the last error into `buf` (truncated to `cap`); returns its full byte length.
///
/// # Safety
/// `buf` must be writable for `cap` bytes, or null with `cap == 0`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rsf_last_error(buf: *mut u8, cap: usize) -> usize {
    let err = lock(&LAST_ERROR);
    let n = err.len().min(cap);
    if n > 0 && !buf.is_null() {
        // SAFETY: `n <= cap` and the caller guarantees `buf` is writable for `cap` bytes.
        unsafe { std::ptr::copy_nonoverlapping(err.as_ptr(), buf, n) };
    }
    err.len()
}

/// # Safety
/// `name_ptr`/`name_len` must describe a readable UTF-8 buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rsf_on_player_connected(steam_id: u64, name_ptr: *const u8, name_len: usize) -> i32 {
    // SAFETY: forwarded caller contract.
    let name = match unsafe { utf8(name_ptr, name_len) } {
        Ok(n) => n.to_owned(),
        Err(code) => return code,
    };
    guarded("rsf_on_player_connected", || {
        with_runtime(|rt| {
            rt.on_player_connected(&Player { steam_id, name });
            0
        })
    })
}

/// Bitmask (`HOOK_*` in `runtime.rs`) of hooks wanted by healthy mods; 0 with no runtime.
#[unsafe(no_mangle)]
pub extern "C" fn rsf_mods_hooks() -> u32 {
    guard(0, || lock(&RUNTIME).as_ref().map_or(0, ModRuntime::subscribed_hooks))
}

/// # Safety
/// `prefab_ptr`/`prefab_len` must describe a readable UTF-8 buffer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rsf_on_entity_spawned(id: u64, prefab_ptr: *const u8, prefab_len: usize, x: f32, y: f32, z: f32) -> i32 {
    // SAFETY: forwarded caller contract.
    let prefab = match unsafe { utf8(prefab_ptr, prefab_len) } {
        Ok(p) => p.to_owned(),
        Err(code) => return code,
    };
    guarded("rsf_on_entity_spawned", || {
        with_runtime(|rt| {
            rt.on_entity_spawned(&Entity { id, prefab, pos: Vec3 { x, y, z } });
            0
        })
    })
}

/// # Safety
/// `out` must be a valid, writable `DamageOutcomeRepr`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rsf_on_entity_take_damage(
    victim: u64,
    attacker: u64,
    has_attacker: u32,
    amount: f32,
    out: *mut DamageOutcomeRepr,
) -> i32 {
    if out.is_null() {
        return set_error("null outcome pointer");
    }
    let damage = Damage { victim, attacker: (has_attacker != 0).then_some(attacker), amount };
    let mut outcome = DamageOutcome { cancelled: false, scale: 1.0 };
    let code = guarded("rsf_on_entity_take_damage", || {
        with_runtime(|rt| {
            outcome = rt.on_entity_take_damage(&damage);
            0
        })
    });
    // SAFETY: checked non-null above; caller guarantees validity.
    unsafe { out.write(DamageOutcomeRepr { cancelled: u32::from(outcome.cancelled), scale: outcome.scale }) };
    code
}

/// Exposes the queued command buffer. Pointers stay valid until the next dispatch or
/// `rsf_commands_clear`; the bridge applies and clears once per drain.
///
/// # Safety
/// All out-pointers must be valid and writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn rsf_commands(
    out_items: *mut *const CommandRepr,
    out_len: *mut usize,
    out_text: *mut *const u8,
    out_text_len: *mut usize,
) -> i32 {
    if out_items.is_null() || out_len.is_null() || out_text.is_null() || out_text_len.is_null() {
        return set_error("null out-pointer");
    }
    let slot = lock(&RUNTIME);
    let (items, text): (&[CommandRepr], &[u8]) = match slot.as_ref() {
        Some(rt) => (rt.commands().items(), rt.commands().text()),
        None => (&[], &[]),
    };
    // SAFETY: all four checked non-null above; caller guarantees they are writable. The buffers
    // outlive the lock because only dispatch/clear (main-thread, after the bridge is done) mutate them.
    unsafe {
        out_items.write(items.as_ptr());
        out_len.write(items.len());
        out_text.write(text.as_ptr());
        out_text_len.write(text.len());
    }
    0
}

#[unsafe(no_mangle)]
pub extern "C" fn rsf_commands_clear() {
    guard((), || {
        if let Some(rt) = lock(&RUNTIME).as_mut() {
            rt.clear_commands();
        }
    });
}
