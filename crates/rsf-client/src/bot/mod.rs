//! `rsf-client bot`: N headless bots in one process, each its own connection, generating
//! sessions for the botfarm (docs/design/BOTFARM.md, docs/client/HEADLESS-CLIENT.md § Bots).

mod agent;
mod args;
mod catalog;
mod config;
mod ground;
mod log;
mod observe;
mod rng;
mod scenario;
mod shared;
mod steps;
pub mod surface;
mod templates;
mod truth;
pub mod view;

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

pub use config::{USAGE, parse};
pub use shared::BotConfig;

use crate::error::Result;

/// Runs every bot until `duration`, then prints the action × outcome histogram.
pub async fn run(cfg: BotConfig) -> Result<()> {
    crate::target::check_target(cfg.server)?;
    let surface = surface::Surface::load(cfg.surface.as_deref())?;
    let coverage = surface::Coverage::load(cfg.coverage.as_deref())?;
    let truth = truth::Truth::load(&cfg.truth)?;
    let terrain = match &cfg.map {
        Some(p) => Some(ground::load(p)?),
        None => None,
    };
    tracing::info!(
        rpcs = surface.rpcs.len(),
        console = surface.console.len(),
        covered = coverage.0.len(),
        prefabs = truth.prefabs.len(),
        terrain = terrain.is_some(),
        "bot data loaded"
    );
    let log = log::IntentLog::open(cfg.out.as_deref())?;
    let deadline = Instant::now() + cfg.duration;
    let sh = Rc::new(shared::Shared {
        surface,
        truth,
        coverage,
        local: RefCell::new(HashMap::new()),
        log: log.clone(),
        terrain,
        board: RefCell::new(shared::Board::default()),
        cfg,
    });
    let set = tokio::task::LocalSet::new();
    for i in 0..sh.cfg.bots {
        let bot = agent::Bot::new(i, sh.clone());
        set.spawn_local(scenario::run_bot(bot, deadline));
    }
    set.await;
    let mut l = log.borrow_mut();
    l.flush();
    println!("{}", l.summary());
    Ok(())
}

#[cfg(test)]
#[path = "../tests/bot.rs"]
mod tests;
