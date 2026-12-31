//! rsf-server in-process on loopback with the replayed life's forced spawn, its capture in the
//! output folder, and a tracing layer that keeps every `rsf_server` line with its unix time.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use rsf_server::conn::auth::DevAuth;
use rsf_server::{RunningServer, ServerConfig};
use serde::Serialize;
use tracing::field::{Field, Visit};
use tracing_subscriber::layer::{Context, Layer};

#[derive(Debug, Clone, Serialize)]
pub struct LogLine {
    pub t: f64,
    pub level: String,
    pub target: String,
    pub message: String,
}

#[derive(Clone, Default)]
pub struct LogSink {
    lines: Arc<Mutex<Vec<LogLine>>>,
    /// Unix seconds lines are stamped with instead of the wall clock (lockstep mode).
    clock: Arc<Mutex<Option<f64>>>,
}

impl LogSink {
    pub fn take(&self) -> Vec<LogLine> {
        std::mem::take(&mut *self.lines.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn set_clock(&self, t: Option<f64>) {
        *self.clock.lock().unwrap_or_else(PoisonError::into_inner) = t;
    }

    fn now(&self) -> f64 {
        self.clock
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .unwrap_or_else(unix_now)
    }
}

struct Message(String);

impl Visit for Message {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            _ = write!(self.0, "{value:?}");
        } else {
            _ = write!(self.0, " {}={value:?}", field.name());
        }
    }
}

impl<S: tracing::Subscriber> Layer<S> for LogSink {
    fn on_event(&self, event: &tracing::Event<'_>, _: Context<'_, S>) {
        let meta = event.metadata();
        if !meta.target().starts_with("rsf_server") {
            return;
        }
        let mut m = Message(String::new());
        event.record(&mut m);
        let line = LogLine {
            t: self.now(),
            level: meta.level().to_string(),
            target: meta.target().to_owned(),
            message: m.0,
        };
        self.lines
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(line);
    }
}

pub fn unix_now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// The window's clan database, beside its `--save` (botfarm's snapshot of vanilla's).
pub const CLANS_DB: &str = "window.clans.db";
/// Likewise what its players had learned.
pub const BLUEPRINTS_DB: &str = "window.blueprints.db";
/// Likewise the uploaded pictures; without it they count as missing (`signs::loading`).
pub const FILES_DB: &str = "window.files.db";
/// Before the name of each file of the identity's `serveremoji` folder.
const EMOJI: &str = "window.emoji.";

#[derive(Clone)]
pub struct ServerOpts {
    pub map: PathBuf,
    pub save: PathBuf,
    pub truth: PathBuf,
    pub colliders: Option<PathBuf>,
    /// More `+name value` settings, appended last.
    pub extra: Vec<String>,
}

/// Boots the server for one life; its capture goes to `capture`.
pub fn boot(o: &ServerOpts, spawn: [f32; 3], yaw: f32, capture: &Path) -> Result<RunningServer, String> {
    RunningServer::spawn(config(o, Some((spawn, yaw)), capture)?, Box::new(DevAuth::default())).map_err(|e| format!("server: {e}"))
}

/// The recording's emoji pictures beside `save`, `window.emoji.<file>`, in the folder's order.
pub fn emoji_files(save: &Path) -> Vec<String> {
    let dir = save.parent().and_then(|d| std::fs::read_dir(d).ok());
    let names = dir.into_iter().flatten().flatten().filter_map(|f| f.file_name().into_string().ok());
    names.filter(|n| n.starts_with(EMOJI)).collect()
}

/// The server's own folder beside `capture`, new for each replay, with the recorded emoji in it; none without any.
fn server_folder(save: &Path, capture: &Path) -> Result<Option<PathBuf>, String> {
    let files = emoji_files(save);
    let Some(out) = capture.parent().filter(|_| !files.is_empty() && !capture.as_os_str().is_empty()) else { return Ok(None) };
    let root = out.join("serverfolder");
    let folder = root.join("serveremoji");
    let failed = |e: std::io::Error| format!("{}: {e}", root.display());
    if root.exists() {
        std::fs::remove_dir_all(&root).map_err(failed)?;
    }
    std::fs::create_dir_all(&folder).map_err(failed)?;
    for name in files {
        std::fs::copy(save.with_file_name(&name), folder.join(&name[EMOJI.len()..])).map_err(failed)?;
    }
    Ok(Some(root))
}

/// Recorded vehicles stay on their recorded poses whatever a live server's default is; an entry's or a run's own server
/// args come later and win.
const PHYSX: [&str; 6] = ["+rsf.physx", "0", "+rsf.physx.rides", "0", "+rsf.physx.thrown", "0"];

/// The server settings for one life (with its forced spawn) or for several players (whose
/// spawns are pinned per player).
pub fn config(o: &ServerOpts, spawn: Option<([f32; 3], f32)>, capture: &Path) -> Result<ServerConfig, String> {
    ServerConfig::from_args(args(o, spawn, capture)?)
}

fn args(o: &ServerOpts, spawn: Option<([f32; 3], f32)>, capture: &Path) -> Result<Vec<String>, String> {
    let mut args: Vec<String> = vec![
        "+rsf.map".into(),
        o.map.display().to_string(),
        "+rsf.save".into(),
        o.save.display().to_string(),
        "+rsf.truth".into(),
        o.truth.display().to_string(),
        "+server.ip".into(),
        "127.0.0.1".into(),
        "+server.port".into(),
        "0".into(),
        "+rsf.query".into(),
        "false".into(),
        "+rsf.cfgdir".into(),
        "none".into(),
    ];
    args.extend(PHYSX.map(String::from));
    if let Some((p, yaw)) = spawn {
        args.extend(["+rsf.spawnpoint".into(), format!("{},{},{},{yaw}", p[0], p[1], p[2])]);
    }
    args.extend(["+rsf.capture".into(), capture.display().to_string()]);
    if let Some(c) = &o.colliders {
        args.extend(["+rsf.colliders".into(), c.display().to_string()]);
    }
    // Vanilla keeps clans, learned blueprints and uploads out of the save; botfarm copies their files beside window.sav.
    for (file, seed) in [(CLANS_DB, "+rsf.clans.seed"), (BLUEPRINTS_DB, "+rsf.blueprints.seed"), (FILES_DB, "+rsf.files.seed")] {
        let db = o.save.with_file_name(file);
        if db.is_file() {
            args.extend([seed.into(), db.display().to_string()]);
        }
    }
    if let Some(folder) = server_folder(&o.save, capture)? {
        args.extend(["+rsf.serverfolder".into(), folder.display().to_string()]);
    }
    args.extend(o.extra.iter().cloned());
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_replay_names_every_physx_convar_and_its_own_args_win() {
        let mut o = ServerOpts { map: "m".into(), save: "s".into(), truth: "t".into(), colliders: None, extra: Vec::new() };
        let last = |o: &ServerOpts, name: &str| {
            let a = args(o, None, Path::new("c")).ok()?;
            a.iter().rposition(|x| x == name).map(|i| a[i + 1].clone())
        };
        assert_eq!((last(&o, "+rsf.physx").as_deref(), last(&o, "+rsf.physx.rides").as_deref()), (Some("0"), Some("0")));
        assert_eq!(last(&o, "+rsf.physx.thrown").as_deref(), Some("0"));
        o.extra = ["+rsf.physx", "1", "+rsf.physx.rides", "1"].map(String::from).to_vec();
        assert_eq!((last(&o, "+rsf.physx").as_deref(), last(&o, "+rsf.physx.rides").as_deref()), (Some("1"), Some("1")));
    }
}
