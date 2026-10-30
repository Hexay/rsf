//! The server console's input (`ServerConsole`): stdin lines handed to the sim thread, which runs
//! them with [`super::Source::Server`].

use std::io::BufRead;
use std::thread;

/// Reads stdin on its own thread until EOF, a read error, or `deliver` returning false. A closed
/// or redirected stdin (tools launching the binary) just ends it.
pub fn spawn(deliver: impl Fn(String) -> bool + Send + 'static) {
    let started = thread::Builder::new().name("rsf-console".into()).spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else {
                return;
            };
            if !line.trim().is_empty() && !deliver(line) {
                return;
            }
        }
    });
    if let Err(e) = started {
        tracing::warn!("server console: {e}");
    }
}
