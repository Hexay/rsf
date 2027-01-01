//! A live server's autosave: its finished bytes go to the disk on a thread, one save at a time.
//! See docs/server/PERSISTENCE.md.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::{Builder, JoinHandle};
use std::time::Duration;

/// A save's finished bytes on their way to `path`; `n` entities, `records`: what building them took the tick.
pub struct Job {
    pub path: PathBuf,
    pub bytes: Vec<u8>,
    pub n: usize,
    pub backups: i32,
    pub records: Duration,
}

impl Job {
    /// Writes the file; a failure is logged and leaves the old one.
    pub fn run(&self) -> bool {
        let path = self.path.display();
        match super::write::write_file(&self.path, &self.bytes, self.backups) {
            Ok(disk) => {
                let (n, len, records) = (self.n, self.bytes.len(), self.records);
                tracing::info!("Saved {n} ents to {path} ({len} bytes), records {records:.1?}, {disk}");
                true
            }
            Err(e) => {
                tracing::error!("Couldn't write save file {path}: {e}");
                false
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Writer(Arc<Mutex<Option<JoinHandle<()>>>>);

impl Writer {
    fn running(&self) -> MutexGuard<'_, Option<JoinHandle<()>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn busy(&self) -> bool {
        self.running().as_ref().is_some_and(|h| !h.is_finished())
    }

    /// Returns once nothing is being written.
    pub fn wait(&self) {
        let running = self.running().take();
        if running.is_some_and(|h| h.join().is_err()) {
            tracing::error!("Couldn't write save file: its thread panicked");
        }
    }

    /// Runs `job` on a thread of its own, after the one before it.
    pub fn start(&self, job: impl FnOnce() + Send + 'static) {
        self.wait();
        match Builder::new().name("rsf-save".into()).spawn(job) {
            Ok(h) => *self.running() = Some(h),
            Err(e) => tracing::error!("Couldn't write save file: no thread: {e}"),
        }
    }
}
