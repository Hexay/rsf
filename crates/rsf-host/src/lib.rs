//! Native host loaded by the C# bridge (`bridge/`). Every export is `extern "C"`, prefixed `rsf_`
//! (unprefixed names collide with libc/CRT symbols once loaded into the server), and runs inside
//! [`guard`] so a panic never unwinds into Mono.

use std::panic::{UnwindSafe, catch_unwind};

pub mod commands;
#[cfg(feature = "wasm")]
pub mod mods;
pub mod spike;

/// Bumped on any breaking change to the export set; the bridge refuses a mismatched host.
pub const ABI_VERSION: u32 = 3;

pub(crate) fn guard<T>(fallback: T, f: impl FnOnce() -> T + UnwindSafe) -> T {
    catch_unwind(f).unwrap_or(fallback)
}

#[unsafe(no_mangle)]
pub extern "C" fn rsf_abi_version() -> u32 {
    ABI_VERSION
}
