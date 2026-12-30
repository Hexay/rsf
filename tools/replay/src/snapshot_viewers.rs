//! Who got each snapshot of the merged capture (`vehicle_tracks`), read off the member sessions.

use std::collections::{HashMap, HashSet};

use capdiff::session::Session;
use rsf_net::{Direction, Packet};

/// Per-viewer facts about the merged capture's snapshots, keyed `(uid, unix µs)`.
#[derive(Default)]
pub struct Viewers {
    /// Each snapshot that repeated an entity's flags to the same viewer, with no `GroupEnter`,
    /// `GroupLeave` or `EntityDestroy` between (a (re)subscribe resends unchanged; a respawn enters
    /// every group again without leaving).
    pub repeats: HashSet<(u64, i64)>,
    /// Each single-viewer snapshot's viewer (its connection; `send_rounds`).
    pub conn: HashMap<(u64, i64), u64>,
}

/// [`Viewers`] of every member session.
pub fn viewers<'a>(sessions: impl Iterator<Item = &'a Session>) -> Viewers {
    let mut out = Viewers::default();
    for s in sessions {
        let mut last: HashMap<u64, (u32, i32)> = HashMap::new();
        for p in s.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
            match p.packet(){
                Some(Packet::Entities(e)) => {
                    let (Some(n), Some(b)) = (&e.entity.base_networkable, e.entity.base_entity.as_deref()) else { continue };
                    let key = (n.uid.0, micros(s.start + p.t));
                    if !p.shared {
                        out.conn.insert(key, s.conn);
                    }
                    if last.insert(n.uid.0, (n.group, b.flags)).is_some_and(|(_, f)| f == b.flags) {
                        out.repeats.insert(key);
                    }
                }
                Some(Packet::GroupLeave(g)) => last.retain(|_, v| v.0 != g.0),
                Some(Packet::GroupEnter(g)) => last.retain(|_, v| v.0 != g.0),
                Some(Packet::EntityDestroy(d)) => {
                    last.remove(&d.id);
                }
                _ => {}
            }
        }
    }
    out
}

pub fn micros(unix: f64) -> i64 {
    (unix * 1e6).round() as i64
}
