//! `--signals` (offline): rsf-game writes the director's signal file itself (start, scene,
//! capture + hold, done), so tools that follow a director (`fidelity capture`, RenderDoc's
//! trigger.py) run against an offline render exactly as against a live session.

use bevy::prelude::*;
use fidelity::signal::{Event, Signal, SignalWriter};
use std::time::Instant;

#[derive(Resource)]
pub struct OfflineSignals {
    writer: Option<SignalWriter>,
    started: Instant,
}

impl OfflineSignals {
    /// Truncates the run's signal file and writes `start` (no writer when `enabled` is false).
    pub fn new(enabled: bool, path: &std::path::Path) -> Self {
        let writer = enabled
            .then(|| SignalWriter::create(path))
            .transpose()
            .unwrap_or_else(|e| {
                warn!("fidelity: signal file {}: {e}", path.display());
                None
            });
        if writer.is_some() {
            info!("fidelity: writing director signals to {}", path.display());
        }
        let mut s = Self {
            writer,
            started: Instant::now(),
        };
        s.emit(Event::Start, "", 0);
        s
    }

    pub fn enabled(&self) -> bool {
        self.writer.is_some()
    }

    pub fn emit(&mut self, event: Event, scene: &str, hold_ms: u64) {
        let Some(w) = &mut self.writer else { return };
        let s = Signal {
            seq: 0,
            event,
            scene: scene.into(),
            t_ms: self.started.elapsed().as_millis() as u64,
            run: "rsf-game-offline".into(),
            hold_ms,
            poses: Vec::new(),
        };
        if let Err(e) = w.append(s) {
            warn!("fidelity: signal: {e}");
        }
    }
}
