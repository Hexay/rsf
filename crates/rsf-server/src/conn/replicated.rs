//! `ConsoleSystem.Index.Server.Replicated`: the convars every client mirrors.

use bevy_ecs::prelude::{Resource, World};

use super::Connections;
use crate::config::ServerConfig;
use crate::net::{ConnId, Outbox, SendInfo};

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

/// port: ServerMgr.OnReplicatedVarChanged — a replicated convar's new `String` to every connected
/// connection (one entry). Other names: nothing.
#[crate::probe::hit]
pub fn on_replicated_var_changed(world: &mut World, full_name: &str, value: &str) {
    let Some(mut vars) = world.get_resource_mut::<ReplicatedVars>() else { return };
    let Some((_, v)) = vars.0.iter_mut().find(|(k, _)| k == full_name) else { return };
    value.clone_into(v);
    let Some(all) = world.get_resource::<Connections>() else { return };
    let mut conns: Vec<ConnId> = all.0.keys().copied().filter(|&c| super::connection(world, c).is_some_and(|c| c.connected)).collect();
    conns.sort_unstable();
    let msg = rsf_net::ConsoleReplicatedVars(vec![(full_name.to_owned(), value.to_owned())]);
    let Some(mut out) = world.get_resource_mut::<Outbox>() else { return };
    for c in conns {
        out.send_payload(c, &msg, SendInfo::RELIABLE);
    }
}
