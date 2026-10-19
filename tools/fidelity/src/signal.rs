//! The director's signal file: one JSON object per line, appended as the run advances. Capture
//! tools tail it (polling; loopback-free and survives either side restarting).

use serde::{Deserialize, Serialize};
use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Event {
    /// A new run started; earlier lines belong to older runs.
    Start,
    /// Players were moved to the scene; it is settling.
    Scene,
    /// Capture now; the scene holds for `hold_ms`.
    Capture,
    /// Every scene was captured.
    Done,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct Signal {
    pub seq: u64,
    pub event: Event,
    #[serde(default)]
    pub scene: String,
    /// Milliseconds since the director started.
    pub t_ms: u64,
    /// Run id (`Start` stamps it; later lines repeat it).
    #[serde(default)]
    pub run: String,
    #[serde(default)]
    pub hold_ms: u64,
    /// `capture` only: every player's pose as the server saw it (from their own ticks).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub poses: Vec<crate::meta::PlayerPose>,
}

/// Appends signals, flushing each line.
pub struct SignalWriter {
    file: File,
    seq: u64,
}

impl SignalWriter {
    /// Creates (truncating) the file and its directory.
    pub fn create(path: &Path) -> io::Result<Self> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        Ok(Self {
            file: File::create(path)?,
            seq: 0,
        })
    }

    /// Writes one line with the next sequence number and returns it.
    pub fn append(&mut self, mut s: Signal) -> io::Result<Signal> {
        self.seq += 1;
        s.seq = self.seq;
        let line = serde_json::to_string(&s).map_err(io::Error::other)?;
        writeln!(self.file, "{line}")?;
        self.file.flush()?;
        Ok(s)
    }
}

/// Reads lines appended since the last call; tolerates the file not existing yet, being
/// truncated (a new run), and a partially written last line.
pub struct SignalTail {
    path: PathBuf,
    offset: u64,
    partial: String,
}

impl SignalTail {
    /// Starts at the current end of the file, so only signals written from now on are seen.
    pub fn from_end(path: &Path) -> Self {
        let offset = std::fs::metadata(path).map_or(0, |m| m.len());
        Self {
            path: path.to_path_buf(),
            offset,
            partial: String::new(),
        }
    }

    pub fn from_start(path: &Path) -> Self {
        Self {
            path: path.to_path_buf(),
            offset: 0,
            partial: String::new(),
        }
    }

    /// New complete signals; malformed lines are skipped.
    pub fn poll(&mut self) -> Vec<Signal> {
        let Ok(mut f) = OpenOptions::new().read(true).open(&self.path) else {
            return Vec::new();
        };
        let len = f.metadata().map_or(0, |m| m.len());
        if len < self.offset {
            self.offset = 0;
            self.partial.clear();
        }
        if f.seek(SeekFrom::Start(self.offset)).is_err() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut reader = BufReader::new(&mut f);
        let mut line = String::new();
        while let Ok(n) = reader.read_line(&mut line) {
            if n == 0 {
                break;
            }
            self.offset += n as u64;
            if !line.ends_with('\n') {
                self.partial.push_str(&line);
                break;
            }
            let full = std::mem::take(&mut self.partial) + line.trim_end();
            if let Ok(s) = serde_json::from_str::<Signal>(&full) {
                out.push(s);
            }
            line.clear();
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writer_and_tail_round_trip_across_truncation() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("fidelity-signal-{}", std::process::id()));
        let path = dir.join("s.jsonl");
        let mut tail = SignalTail::from_end(&path);
        assert!(tail.poll().is_empty());
        let mut w = SignalWriter::create(&path)?;
        let sig = |event, scene: &str| Signal {
            seq: 0,
            event,
            scene: scene.into(),
            t_ms: 5,
            run: "r".into(),
            hold_ms: 0,
            poses: Vec::new(),
        };
        w.append(sig(Event::Start, ""))?;
        w.append(sig(Event::Capture, "a"))?;
        let got = tail.poll();
        assert_eq!(got.len(), 2);
        assert_eq!(
            (got[1].seq, got[1].event, got[1].scene.as_str()),
            (2, Event::Capture, "a")
        );
        assert!(tail.poll().is_empty());
        let mut w = SignalWriter::create(&path)?;
        w.append(sig(Event::Done, ""))?;
        let got = tail.poll();
        assert_eq!((got.len(), got[0].event), (1, Event::Done));
        std::fs::remove_dir_all(&dir)
    }
}
