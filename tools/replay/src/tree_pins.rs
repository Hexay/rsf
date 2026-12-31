//! Trees and bushes vanilla's population tick spawned in the window where no client held their group: the wire has them only in
//! TreeManager.OnTreeSpawned's `CLIENT_TreeSpawned` (uid, prefab, half-precision position). Pinned with the end save's pose, which
//! has the rotation too; one the end save lacks is not pinned.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use capdiff::names::Names;
use rsf_net::{Direction, NetReader, Packet};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::{Entity, Tree};
use serde_json::Value;

use crate::plan::{Life, Plan};
use crate::world::WorldPin;

/// uid → (prefab, seconds after FinishLoading) of each tree announced in the span, without the replayed clients' `entity.spawn`s.
fn announced(plan: &Plan, life: &Life, names: &Names) -> BTreeMap<u64, (u32, f64)> {
    let (mut out, mut commanded) = (BTreeMap::new(), HashSet::new());
    let span = |p: &&capdiff::session::Pkt| p.dir == Direction::ServerToClient && (life.finish_loading..life.end).contains(&p.t);
    for p in plan.session.packets.iter().filter(span) {
        match p.packet() {
            Some(Packet::ConsoleMessage(m)) => commanded.extend(crate::view::spawn_reply(&m.0).map(|(_, id)| id)),
            Some(Packet::RpcMessage(r)) if names.get(r.name_id) == "client_treespawned" => {
                if let Ok(t) = NetReader::new(&r.args).proto::<Tree>(Limits::rpc()) {
                    out.entry(t.net_id.0).or_insert((t.prefab_id, p.t - life.finish_loading));
                }
            }
            _ => {}
        }
    }
    out.retain(|uid, _| !commanded.contains(uid));
    out
}

fn pins(known: &HashSet<u64>, trees: &BTreeMap<u64, (u32, f64)>, end: &[Entity], names: &Names) -> Vec<WorldPin> {
    let saved: HashMap<u64, &Entity> = end.iter().filter_map(|e| Some((e.base_networkable.as_deref()?.uid.0, e))).collect();
    let pin = |(&uid, &(prefab, at)): (&u64, &(u32, f64))| {
        let b = saved.get(&uid)?.base_entity.as_deref()?;
        Some(WorldPin {
            uid,
            prefab,
            path: names.get(prefab),
            pos: [b.pos.x, b.pos.y, b.pos.z],
            rot: [b.rot.x, b.rot.y, b.rot.z],
            at: Some(at),
            sink: None,
            sink_group: Vec::new(),
            sunk: false,
            unsaved: false,
            snapshot: String::new(),
            children: Vec::new(),
            population: None,
            group_spawn: false,
        })
    };
    trees.iter().filter(|(uid, _)| !known.contains(uid)).filter_map(pin).collect()
}

/// Adds them to the `world` pins that lack them.
pub fn merge(world: &mut Vec<Value>, plan: &Plan, life: &Life, end: &Path, names: &Names) {
    let trees = announced(plan, life, names);
    if trees.is_empty() {
        return;
    }
    let end = match rsf_server::world::sav::load(end) {
        Ok(s) => s.entities,
        Err(e) => return tracing::warn!("tree pins off: {}: {e}", end.display()),
    };
    let known: HashSet<u64> = world.iter().filter_map(|p| p["uid"].as_u64()).collect();
    let new = pins(&known, &trees, &end, names);
    let unseen = trees.keys().filter(|u| !known.contains(u)).count();
    tracing::info!("tree pins: {} of {unseen} trees without a snapshot pinned", new.len());
    world.extend(new.iter().filter_map(|p| serde_json::to_value(p).ok()));
    world.sort_by_key(|p| p["uid"].as_u64().unwrap_or(0));
}

#[cfg(test)]
mod tests {
    use super::*;
    use rsf_proto::generated::global::NetworkableId;
    use rsf_proto::generated::protobuf::{BaseEntity, BaseNetworkable};

    #[test]
    fn only_unseen_trees_the_end_save_has() {
        let saved = |uid: u64, yaw: f32| {
            let mut b = BaseEntity::default();
            b.pos.x = 5.5;
            b.rot.y = yaw;
            let n = BaseNetworkable { uid: NetworkableId(uid), group: 0, prefab_id: 7 };
            Entity { base_networkable: Some(Box::new(n)), base_entity: Some(Box::new(b)), ..Default::default() }
        };
        let trees = BTreeMap::from([(10, (7, 1.0)), (11, (7, 2.0)), (12, (7, 3.0))]);
        let got = pins(&HashSet::from([10]), &trees, &[saved(10, 1.0), saved(11, 90.0)], &Names::default());
        assert_eq!(got.iter().map(|p| (p.uid, p.at, p.pos[0], p.rot[1])).collect::<Vec<_>>(), [(11, Some(2.0), 5.5, 90.0)]);
    }
}
