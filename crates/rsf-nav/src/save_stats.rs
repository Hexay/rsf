//! `NavmeshSaveStats` / `NavmeshSaveThreadResult` and the save-completion log line.

use crate::navigation::{LOG_PREFIX, NavLog};

/// `NavmeshSaveReplaceMode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReplaceMode {
    #[default]
    None,
    Move,
    Replace,
    Copy,
}

impl ReplaceMode {
    /// The enum's `ToString()` (ZString appends an enum by name).
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Move => "Move",
            Self::Replace => "Replace",
            Self::Copy => "Copy",
        }
    }
}

/// `NavMeshSavePhases`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SavePhases {
    pub gather_ms: f64,
    pub compress_wait_ms: f64,
    pub write_ms: f64,
    pub flush_ms: f64,
    pub file_bytes: i64,
}

/// `NavmeshSaveStats`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SaveStats {
    pub valid: bool,
    pub succeeded: bool,
    pub failure: Option<String>,
    pub main_ms: f64,
    pub thread_ms: f64,
    pub replace_ms: f64,
    pub bytes: i64,
    pub pending_tiles: i32,
    pub dirty_tiles: i32,
    pub data_version_delta: i32,
    pub replace_mode: ReplaceMode,
    pub wrote_delta: bool,
    pub delta_appended_bytes: i64,
    pub delta_base_bytes: i64,
    pub delta_budget: f32,
    pub thread_id: i32,
    pub phases_valid: bool,
    pub phases: SavePhases,
}

/// `NavmeshSaveThreadResult`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SaveThreadResult {
    pub stats: SaveStats,
    pub warning: Option<String>,
}

/// .NET `"F1"`.
// TODO(exact): .NET rounds a decimal midpoint away from zero, Rust's `{:.1}` to even.
pub fn f1(x: f64) -> String {
    format!("{x:.1}")
}

/// .NET `"0.####"` of a float.
// TODO(exact): .NET formats the float's shortest round-trip digits, then rounds away from zero.
pub fn up_to_4(x: f32) -> String {
    let s = format!("{:.4}", f64::from(x));
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

impl SaveStats {
    /// port: Rust.Ai.Gen2.Nav.NavmeshSaveStats.Describe
    pub fn describe(&self) -> String {
        let mut sb = String::new();
        self.append_description(&mut sb);
        sb
    }

    /// port: Rust.Ai.Gen2.Nav.NavmeshSaveStats.AppendDescription
    pub fn append_description(&self, sb: &mut String) {
        if !self.valid {
            sb.push_str("none for this navmesh instance");
            return;
        }
        let head = |sb: &mut String| {
            sb.push_str(&format!(", main {} ms, thread {} ms (id {}), ", f1(self.main_ms), f1(self.thread_ms), self.thread_id));
        };
        if !self.succeeded {
            sb.push_str("FAILED");
            head(sb);
            sb.push_str(&format!(
                "{} tiles were dirty and the next save rewrites the whole file: {}",
                self.dirty_tiles,
                self.failure.as_deref().unwrap_or("")
            ));
            return;
        }
        sb.push_str(if self.wrote_delta { "delta" } else { "full" });
        head(sb);
        if self.wrote_delta {
            sb.push_str("appended in place");
        } else {
            sb.push_str(&format!("replace {} ms ({})", f1(self.replace_ms), self.replace_mode.name()));
        }
        if self.phases_valid {
            let p = &self.phases;
            sb.push_str(&format!(
                ", phases gather {} / compress {} / write {} / flush {} ms",
                f1(p.gather_ms),
                f1(p.compress_wait_ms),
                f1(p.write_ms),
                f1(p.flush_ms)
            ));
        }
        sb.push_str(&format!(
            ", {} bytes on disk, appended {} of a {} byte base (budget {}), {} pending tiles, {} tiles dirty since the last save (version delta {})",
            self.bytes,
            self.delta_appended_bytes,
            self.delta_base_bytes,
            up_to_4(self.delta_budget),
            self.pending_tiles,
            self.dirty_tiles,
            self.data_version_delta
        ));
    }
}

/// port: Rust.Ai.Gen2.Nav.RustNavmesh.CompletionLine
pub fn completion_line(stats: &SaveStats, total: f64) -> String {
    let mut sb = format!("{LOG_PREFIX}Successfully saved navmesh ({} pending tiles) in {} ms, ", stats.pending_tiles, f1(total));
    stats.append_description(&mut sb);
    sb
}

/// port: Rust.Ai.Gen2.Nav.RustNavmesh.LogSaveCompleted
/// `save_warn_ms` = `RustNav.saveWarnMs`.
pub fn log_save_completed(stats: &SaveStats, save_warn_ms: f32, log: &impl NavLog) {
    let total = stats.main_ms + stats.thread_ms + stats.replace_ms;
    let message = completion_line(stats, total);
    if save_warn_ms > 0.0 && total > f64::from(save_warn_ms) {
        log.log_warning(&message);
    } else {
        log.log(&message);
    }
}
