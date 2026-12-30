//! rsf.pins `unseen_moves` (rsf_server::vehicle::unseen_moves): saved bodies vanilla first shows at
//! another place than the save has them, moved by its physics while no client watched.

use std::collections::{BTreeMap, HashMap};

use capdiff::names::Names;
use rsf_net::{Direction, Packet};
use rsf_proto::generated::protobuf::Entity;
use serde::Serialize;

use crate::plan::{Life, Plan};
use crate::vehicle_tracks::{is_tracked, pose};

#[cfg(test)]
#[path = "unseen_moves_tests.rs"]
mod tests;

/// The save's root bodies' positions, by uid.
pub type SavedPlaces = HashMap<u64, [f32; 3]>;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct UnseenMove {
    pub uid: u64,
    pub prefab: u32,
    pub pos: [f32; 3],
    pub rot: [f32; 3],
    pub group: u32,
}

fn is_root(e: &Entity) -> bool {
    e.parent.as_deref().is_none_or(|p| p.uid.0 == 0)
}

pub fn saved_places(entities: &[Entity], names: &Names) -> SavedPlaces {
    let tracked = |e: &&Entity| is_root(e) && e.base_networkable.as_ref().is_some_and(|n| is_tracked(&names.get(n.prefab_id)));
    entities
        .iter()
        .filter(tracked)
        .filter_map(|e| Some((e.base_networkable.as_ref()?.uid.0, pose(e.base_entity.as_deref()?).0)))
        .collect()
}

/// Where each stood when the pins' clock starts, or at its first sighting after. `since`: when a live
/// save was taken (unix); a body watched before then has moved in sight.
pub fn unseen_moves(plan: &Plan, life: &Life, places: &SavedPlaces, since: Option<f64>) -> Vec<UnseenMove> {
    let since = since.map_or(f64::NEG_INFINITY, |t| t - plan.session.start);
    // None: watched
    let mut shown: BTreeMap<u64, Option<UnseenMove>> = BTreeMap::new();
    for p in plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient && p.t < life.end) {
        let joining = p.t <= life.finish_loading;
        match p.packet() {
            Some(Packet::Entities(e)) => {
                let (Some(n), Some(b)) = (&e.entity.base_networkable, e.entity.base_entity.as_deref()) else { continue };
                let (pos, rot) = pose(b);
                let at = (p.t >= since && is_root(&e.entity)).then_some(UnseenMove { uid: n.uid.0, prefab: n.prefab_id, pos, rot, group: n.group });
                let known = shown.entry(n.uid.0).or_insert_with(|| at.clone());
                if joining && known.is_some() {
                    *known = at;
                }
            }
            Some(Packet::EntityPosition(e)) => {
                if let Some(m) = shown.entry(e.id).or_insert(None).as_mut().filter(|_| joining) {
                    m.pos = [e.position.x, e.position.y, e.position.z];
                    m.rot = [e.rotation.x, e.rotation.y, e.rotation.z];
                }
            }
            _ => {}
        }
    }
    shown.into_values().flatten().filter(|m| places.get(&m.uid).is_some_and(|&s| s != m.pos)).collect()
}
