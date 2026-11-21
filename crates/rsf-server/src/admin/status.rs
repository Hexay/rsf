//! `status`, `players`, `say` (ConVar/Admin.cs).

use bevy_ecs::prelude::*;

use super::{active_players, conn_of, display_name, userid};
use crate::config::ServerConfig;
use crate::conn::{ConnState, Connection, connection};
use crate::console::Arg;
use crate::console::text::TextTable;
use crate::console_args::quote_safe;
use crate::entity::Networkable;
use crate::sim::SimTime;

fn net_id(world: &World, e: Entity) -> u64 {
    world.get::<Networkable>(e).map_or(0, |n| n.id.0)
}

/// port: ConVar.Admin.status — the header (without a filter or `--json`), then one row per
/// active player matching the filter. No ping, AntiHack violation level or kick count is kept:
/// those columns are 0.
#[crate::probe::hit]
pub fn status(world: &mut World, arg: &Arg) -> String {
    let mut filter = arg.args.get(0).to_owned();
    if filter == "--json" {
        filter = arg.args.get(1).to_owned();
    }
    let json = arg.args.0.iter().any(|a| a == "--json");
    let players = active_players(world);
    let mut head = String::new();
    if !json && filter.is_empty() {
        let joining = world.query::<&Connection>().iter(world).filter(|c| c.state == ConnState::Welcoming).count();
        let cfg = world.resource::<ServerConfig>();
        head = format!(
            "hostname: {}\nversion : {} secure (secure mode enabled, connected to Steam3)\nmap     : {}\nplayers : {} ({} max) (0 queued) ({joining} joining)\n\n",
            cfg.hostname,
            rsf_net::PROTOCOL,
            cfg.level,
            players.len(),
            cfg.max_players
        );
    }
    let now = world.resource::<SimTime>().seconds();
    let cols = ["id", "name", "ping", "connected", "addr", "owner", "violation", "kicks", "entityId"];
    let mut t = TextTable::new(&cols);
    for e in players {
        let id = userid(world, e).to_string();
        let Some(c) = conn_of(world, e).and_then(|c| connection(world, c)) else {
            t.add_row(vec![id, "NO CONNECTION".into()]);
            continue;
        };
        let owner = c.owner_id.to_string();
        let name = quote_safe(&display_name(world, e));
        let addr = c.addr.to_string();
        // Connection.GetSecondsConnected: a double difference cast to float, then its ToString
        let secs = format!("{}s", rsf_vectors::cs_format::single((f64::from(now) - c.connected_at.as_secs_f64()) as f32));
        let hit = filter.is_empty()
            || name.to_lowercase().contains(&filter.to_lowercase())
            || id.contains(&filter)
            || owner.contains(&filter)
            || addr.contains(&filter);
        if hit {
            let owner = if owner == id { String::new() } else { owner };
            let row = [id, name, "0".into(), secs, addr, owner, "0.0".into(), "0".into(), net_id(world, e).to_string()];
            t.add_row(row.into());
        }
    }
    if json { t.to_json(&[]) } else { head + &t.to_string() }
}

/// port: ConVar.Admin.players — no network queues exist, so `updt`/`dist` are 0, as is `ping`.
#[crate::probe::hit]
pub fn players(world: &mut World, arg: &Arg) -> String {
    let json = arg.args.0.iter().any(|a| a == "--json");
    let mut t = TextTable::new(&["id", "name", "ping", "updt", "dist", "enId"]);
    for e in active_players(world) {
        let mut name = display_name(world, e);
        if name.chars().count() >= 14 {
            name = name.chars().take(14).collect::<String>() + "..";
        }
        let row = [userid(world, e).to_string(), name, "0".into(), "0".into(), "0".into(), net_id(world, e).to_string()];
        t.add_row(row.into());
    }
    if json { t.to_json(&[2, 3, 4, 5]) } else { t.to_string() }
}

/// port: ConVar.Admin.say — `FullString` (quotes and all) broadcast as SERVER.
#[crate::probe::hit]
pub fn say(world: &mut World, arg: &Arg) -> String {
    crate::conn::chat::broadcast(world, &arg.full, "SERVER", "#eee");
    String::new()
}
