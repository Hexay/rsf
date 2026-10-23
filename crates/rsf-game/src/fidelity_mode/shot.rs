//! Window grabs that survive Bevy dropping a screenshot: it keeps one request per window per
//! frame, and auto exposure reads the window back too (`lighting::exposure`), so a grab that has
//! not been captured after `RETRY_SECONDS` is sent again.

use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const RETRY_SECONDS: f32 = 1.0;

pub struct Grab {
    path: PathBuf,
    done: Arc<AtomicBool>,
    sent_at: f32,
}

impl Grab {
    /// Requests a grab of the primary window into `path`.
    pub fn send(commands: &mut Commands, path: PathBuf, t: f32) -> Self {
        let g = Self {
            path,
            done: Arc::new(AtomicBool::new(false)),
            sent_at: t,
        };
        g.spawn(commands);
        g
    }

    fn spawn(&self, commands: &mut Commands) {
        let (path, done) = (self.path.clone(), self.done.clone());
        let mut save = save_to_disk(path.clone());
        commands.spawn(Screenshot::primary_window()).observe(
            move |shot: On<ScreenshotCaptured>| {
                if done.swap(true, Ordering::SeqCst) {
                    return;
                }
                save(shot);
                println!("fidelity: {}", path.display());
            },
        );
    }

    /// True once saved; re-sends a request that was dropped.
    pub fn poll(&mut self, commands: &mut Commands, t: f32) -> bool {
        if self.done.load(Ordering::SeqCst) {
            return true;
        }
        if t - self.sent_at > RETRY_SECONDS {
            warn!("fidelity: grab of {} lost, re-sending", self.path.display());
            self.sent_at = t;
            self.spawn(commands);
        }
        false
    }
}
