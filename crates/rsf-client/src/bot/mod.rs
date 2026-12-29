//! `rsf-client bot`: N headless bots in one process, each its own connection, generating
//! sessions for the botfarm (docs/design/BOTFARM.md, docs/client/HEADLESS-CLIENT.md § Bots).

mod agent;
mod args;
mod catalog;
mod config;
mod gaps;
mod ground;
mod log;
mod mutate;
mod observe;
mod precond;
pub mod rally;
mod reach;
mod rng;
mod routes;
mod scenario;
mod script;
mod script_deploy;
mod script_ent;
mod script_hold;
mod script_loot;
mod script_move;
mod script_need;
mod script_ride;
mod script_self;
mod script_throw;
mod script_wire;
mod shared;
mod steps;
pub mod surface;
mod templates;
mod truth;
pub mod view;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

pub use config::{USAGE, parse};
pub use shared::BotConfig;

use crate::error::Result;

/// Runs every bot until `duration`, then prints the action × outcome histogram.
pub async fn run(mut cfg: BotConfig) -> Result<()> {
    crate::target::check_target(cfg.server)?;
    let steps = cfg.script.as_deref().map(script::load).transpose()?.map(Rc::new);
    cfg.god |= steps.as_ref().is_some_and(|s| s.iter().any(|s| matches!(s, script::Step::God)));
    let surface = surface::Surface::load(cfg.surface.as_deref())?;
    let coverage = surface::Coverage::load(cfg.coverage.as_deref())?;
    let truth = truth::Truth::load(&cfg.truth)?;
    let items = std::fs::read_to_string(cfg.truth.join("items.json")).ok();
    let gaps = gaps::Gaps::build(&surface, &truth, items.as_deref());
    let ground = match &cfg.map {
        Some(p) => Some(ground::load(p)?),
        None => None,
    };
    tracing::info!(
        rpcs = surface.rpcs.len(),
        console = surface.console.len(),
        covered = coverage.0.len(),
        prefabs = truth.prefabs.len(),
        gap_groups = gaps.groups.len(),
        terrain = ground.is_some(),
        "bot data loaded"
    );
    // Spot heights come from the terrain: without a map the spots are useless.
    let spots = match (&cfg.rallies, &ground) {
        (Some(p), Some(_)) => rally::load(p)?,
        (Some(_), None) => {
            tracing::warn!("--rallies needs --map; ignored");
            Vec::new()
        }
        _ => Vec::new(),
    };
    let log = log::IntentLog::open(cfg.out.as_deref())?;
    let deadline = Instant::now() + cfg.duration;
    let sh = Rc::new(shared::Shared {
        surface,
        truth,
        coverage,
        local: RefCell::new(HashMap::new()),
        log: log.clone(),
        ground,
        boards: (0..cfg.groups.max(1)).map(|_| RefCell::default()).collect(),
        spots,
        gaps,
        next_join: Cell::new(Instant::now()),
        joins_done: Cell::new(0),
        met: RefCell::default(),
        cfg,
    });
    sh.assign_rallies();
    let set = tokio::task::LocalSet::new();
    for i in 0..sh.cfg.total() {
        let bot = agent::Bot::new(i, sh.clone());
        match &steps {
            Some(s) => set.spawn_local(script::run_bot(bot, s.clone(), sh.cfg.out.clone(), deadline)),
            None => set.spawn_local(scenario::run_bot(bot, deadline)),
        };
    }
    // Ctrl+C ends the run with the summary so far (plugin-load soak --once stops the auto bots so).
    tokio::select! {
        _ = set => {}
        _ = tokio::signal::ctrl_c() => tracing::info!("interrupted: summary so far"),
    }
    let mut l = log.borrow_mut();
    l.flush();
    println!("{}", l.summary());
    Ok(())
}

#[cfg(test)]
#[path = "../tests/bot.rs"]
mod tests;
