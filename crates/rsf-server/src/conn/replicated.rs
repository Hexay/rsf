//! `ConsoleSystem.Index.Server.Replicated`: the convars every client mirrors.

use bevy_ecs::prelude::Resource;

use crate::config::ServerConfig;

/// Captured from vanilla (see the file header).
const VANILLA: &str = include_str!("../../data/replicated.tsv");

#[derive(Resource, Debug, Clone)]
pub struct ReplicatedVars(pub Vec<(String, String)>);

impl ReplicatedVars {
    /// Vanilla's values in vanilla's order, with the settings this server owns overridden.
    pub fn new(cfg: &ServerConfig) -> Self {
        let mut vars: Vec<(String, String)> = VANILLA
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .filter_map(|l| l.split_once('\t'))
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        for (k, v) in &mut vars {
            match k.as_str() {
                "player.tickrate_sv" => *v = cfg.player_tickrate.to_string(),
                "nexus.endpoint" => v.clone_from(&cfg.nexus_endpoint),
                _ => {}
            }
        }
        Self(vars)
    }
}
