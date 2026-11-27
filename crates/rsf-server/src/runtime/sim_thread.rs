//! The `rsf-sim` thread. The sim is built on it, not moved onto it: its thread-locals are per
//! thread (docs/server/SERVER.md § Sim thread).

use std::any::Any;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use crate::Error;

/// Starts `rsf-sim`: `boot` builds the sim there, then `run` loops on it. Returns once `boot` is
/// done; a panic in `boot` is this Err, so a broken boot never looks like a running server.
pub fn spawn<S>(
    boot: impl FnOnce() -> S + Send + 'static,
    run: impl FnOnce(S) + Send + 'static,
) -> Result<JoinHandle<()>, Error> {
    let (ready_tx, ready_rx) = mpsc::sync_channel(1);
    let sim = thread::Builder::new().name("rsf-sim".into()).spawn(move || {
        let s = boot();
        _ = ready_tx.send(());
        run(s);
    })?;
    if ready_rx.recv().is_ok() {
        return Ok(sim);
    }
    Err(match sim.join() {
        Err(p) => format!("sim boot panicked: {}", message(&*p)).into(),
        Ok(()) => "sim boot ended without starting".into(),
    })
}

fn message(p: &(dyn Any + Send)) -> &str {
    p.downcast_ref::<&str>().copied().or_else(|| p.downcast_ref::<String>().map(String::as_str)).unwrap_or("(non-string payload)")
}
