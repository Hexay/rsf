//! `+rsf.capture <path>`: every game packet sent or received, in the vanilla tap's JSONL format
//! (`rsf_net::tap`), so capcheck and capdiff read both. Written on the net thread at the transport
//! boundary, as the tap patches `ProcessWrite`/`ProcessRead`. `conn` is the client's RakNet GUID,
//! as vanilla's `connection.guid`; a broadcast is one line per recipient (`to` 1).

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Capture {
    out: BufWriter<File>,
    line: String,
    dirty: bool,
    failed: bool,
}

impl Capture {
    pub fn create(path: &Path) -> io::Result<Self> {
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        Ok(Self {
            out: BufWriter::with_capacity(1 << 20, File::create(path)?),
            line: String::new(),
            dirty: false,
            failed: false,
        })
    }

    pub fn record(&mut self, conn: u64, dir: &str, raw: &[u8]) {
        let t = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0.0, |d| d.as_secs_f64());
        self.record_at(t, conn, dir, raw);
    }

    /// As [`Capture::record`] at unix time `t` (a lockstep driver's virtual clock).
    pub fn record_at(&mut self, t: f64, conn: u64, dir: &str, raw: &[u8]) {
        if !rsf_net::tap::write_line(&mut self.line, t, conn, dir, 1, raw) {
            return;
        }
        let r = self
            .out
            .write_all(self.line.as_bytes())
            .and_then(|()| self.out.write_all(b"\n"));
        self.dirty = true;
        self.check(r);
    }

    /// Called when the driver goes idle, so a killed server leaves a complete file.
    pub fn flush(&mut self) {
        if std::mem::take(&mut self.dirty) {
            let r = self.out.flush();
            self.check(r);
        }
    }

    fn check(&mut self, r: io::Result<()>) {
        if let Err(e) = r
            && !std::mem::replace(&mut self.failed, true)
        {
            tracing::error!("capture write failed (further errors suppressed): {e}");
        }
    }
}
