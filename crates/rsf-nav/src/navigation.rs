//! `RustNavigation`'s statics: the `[RustNav]` log lines and the tunnel-region grid.

use crate::build::params::Bounds;

/// `DebugEx`'s sinks.
pub trait NavLog {
    /// `DebugEx.Log`.
    fn log(&self, message: &str);
    /// `DebugEx.LogWarning`.
    fn log_warning(&self, message: &str);
    /// `UnityEngine.Debug.LogError` (default: dropped).
    fn log_error(&self, _message: &str) {}
}

/// `RustNavigation.LOG_PREFIX`.
pub const LOG_PREFIX: &str = "[RustNav] ";
/// `TUNNEL_REGION_CELL_SIZE`.
pub const TUNNEL_REGION_CELL_SIZE: f32 = 32.0;

/// port: Rust.Ai.Gen2.Nav.RustNavigation.Log
pub fn log(env: &impl NavLog, message: &str) {
    env.log(&format!("{LOG_PREFIX}{message}"));
}

/// port: Rust.Ai.Gen2.Nav.RustNavigation.LogWarning
pub fn log_warning(env: &impl NavLog, message: &str) {
    env.log_warning(&format!("{LOG_PREFIX}{message}"));
}

/// port: Rust.Ai.Gen2.Nav.RustNavigation.LogError
pub fn log_error(env: &impl NavLog, message: &str) {
    env.log_error(&format!("{LOG_PREFIX}{message}"));
}

/// port: Rust.Ai.Gen2.Nav.RustNavigation.GetTunnelCellRange
/// (minX, maxX, minZ, maxZ).
pub fn tunnel_cell_range(b: &Bounds) -> (i32, i32, i32, i32) {
    let (lo, hi) = (b.min(), b.max());
    let cell = |v: f32| rsf_unity::mathf::floor_to_int(v / TUNNEL_REGION_CELL_SIZE);
    (cell(lo[0]), cell(hi[0]), cell(lo[2]), cell(hi[2]))
}
