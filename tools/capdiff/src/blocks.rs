//! `capdiff blocks <capture>`: every building block snapshot the player received — time, uid,
//! prefab, position, grade and `buildingBlock.model` (the conditional model mask) — to compare a
//! skin's model state between vanilla and ours.

use rsf_net::{Direction, Packet};

use crate::names::Names;
use crate::session::Session;

pub fn print(s: &Session, names: &Names) {
    for p in &s.packets {
        let (Some(Packet::Entities(e)), Direction::ServerToClient) = (p.packet(), p.dir) else {
            continue;
        };
        let (Some(n), Some(b)) = (e.entity.base_networkable.as_deref(), e.entity.building_block.as_deref()) else {
            continue;
        };
        let pos = e.entity.base_entity.as_deref().map_or([0.0; 3], |b| [b.pos.x, b.pos.y, b.pos.z]);
        let prefab = names.get(n.prefab_id);
        let short = prefab.rsplit('/').next().unwrap_or_default();
        println!(
            "{:9.3} {:6} {:28} [{:9.3} {:7.3} {:9.3}] grade {} model {:#x}",
            p.t, n.uid.0, short, pos[0], pos[1], pos[2], b.grade, b.model
        );
    }
}
