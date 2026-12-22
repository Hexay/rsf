//! `cui.cui_test`, `cui.cui_test_update`, `cui.endtest` (`ServerUserVar`): the UI test panel, sent
//! to the caller through `CommunityEntity`. Its JSON is the game's own text, read from
//! `<rsf.truth>/cui.json` (`rsre xref <build> strings TestPanel7766 --json`), never from here.

use bevy_ecs::prelude::*;
use serde::Deserialize;

use crate::deployable::ctx::Args;
use crate::entity::rpc;
use crate::net::{ConnId, Outbox};
use crate::truth::StringPool;

/// One `ldstr` of a `cui` method.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Literal {
    method: String,
    value: String,
}

/// The reply of `sub` (`None` for none); outer `None` when it is no command of `cui`.
pub fn run(world: &mut World, conn: ConnId, sub: &str) -> Option<Option<String>> {
    match sub {
        "cui_test" => cui_test(world, conn),
        "cui_test_update" => cui_test_update(world, conn),
        "endtest" => return Some(Some(endtest(world, conn))),
        _ => return None,
    }
    Some(None)
}

/// port: cui.cui_test
#[crate::probe::hit]
fn cui_test(world: &mut World, conn: ConnId) {
    send(world, conn, "AddUI", "cui_test");
}

/// port: cui.cui_test_update
#[crate::probe::hit]
fn cui_test_update(world: &mut World, conn: ConnId) {
    send(world, conn, "AddUI", "cui_test_update");
}

/// port: cui.endtest
#[crate::probe::hit]
fn endtest(world: &mut World, conn: ConnId) -> String {
    send(world, conn, "DestroyUI", "endtest");
    "Ending Test!".to_owned()
}

/// `CommunityEntity.ServerInstance.ClientRPC(Player(rpc, conn), text)`, with `method`'s text.
fn send(world: &mut World, conn: ConnId, name: &str, method: &str) {
    let Some(text) = panel_text(world, method) else { return };
    let Some(id) = crate::plugins::find_community(world) else { return };
    let name_id = world.resource::<StringPool>().get(name);
    rpc::client_rpc(&mut world.resource_mut::<Outbox>(), conn, id, name_id, Args::new().string(&text).0);
}

fn panel_text(world: &World, method: &str) -> Option<String> {
    let path = world.resource::<crate::config::ServerConfig>().truth.join("cui.json");
    let literals: Vec<Literal> = std::fs::read(&path)
        .map_err(|e| e.to_string())
        .and_then(|b| serde_json::from_slice(&b).map_err(|e| e.to_string()))
        .inspect_err(|e| tracing::warn!(target: "rsf_server::validate", "cui.{method} sends nothing: {}: {e}", path.display()))
        .ok()?;
    let prefix = format!("cui::{method}(");
    literals.into_iter().find(|l| l.method.starts_with(&prefix)).map(|l| l.value)
}
