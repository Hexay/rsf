//! Each `entity.spawn` line a client sent in the life and the id vanilla's reply named
//! (`spawned box[123] at …`), for the server's `rsf.pins` `spawn_ids` (rsf_server::entity::id_pins):
//! ours' spawn of the same line takes that id.

use std::collections::VecDeque;

use rsf_net::{Direction, Packet};

use crate::plan::{Life, Plan};

/// `(t, arguments, id)` in send order; a failed spawn (no `spawned` reply) pairs nothing.
pub fn spawn_ids(plan: &Plan, life: &Life) -> Vec<(f64, String, u64)> {
    let mut pending: VecDeque<(f64, String)> = VecDeque::new();
    let mut out = Vec::new();
    for p in plan.session.packets.iter().filter(|p| p.t >= life.finish_loading && p.t < life.end) {
        match (p.packet(), p.dir) {
            (Some(Packet::ConsoleCommandC2S(c)), Direction::ClientToServer) => {
                let line = c.0.trim();
                let (cmd, args) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
                if cmd.eq_ignore_ascii_case("entity.spawn") {
                    pending.push_back((p.t, args.trim().to_owned()));
                }
            }
            (Some(Packet::ConsoleMessage(m)), Direction::ServerToClient) => {
                let Some((stem, id)) = reply(&m.0) else { continue };
                // The reply names the prefab whose file name contains the typed one; lines
                // before it got an error reply.
                let typed = |a: &str| a.split_whitespace().next().unwrap_or("").trim_matches('"').to_lowercase();
                if let Some(i) = pending.iter().position(|(_, a)| stem.contains(&typed(a)))
                    && let Some((t, args)) = pending.drain(..=i).next_back()
                {
                    out.push((t, args, id));
                }
            }
            _ => {}
        }
    }
    out
}

/// The lowercase name and id in `spawned name[id] at …`.
fn reply(text: &str) -> Option<(String, u64)> {
    let rest = text.trim_start().strip_prefix("spawned ")?;
    let open = rest.find('[')?;
    let close = rest[open..].find(']')? + open;
    Some((rest[..open].to_lowercase(), rest[open + 1..close].parse().ok()?))
}

#[cfg(test)]
mod tests {
    #[test]
    fn reply_reads_the_name_and_bracketed_id() {
        assert_eq!(super::reply("spawned cow[35302] at (1.00, 2.00, 3.00)"), Some(("cow".into(), 35302)));
        assert_eq!(super::reply("Couldn't spawn cow"), None);
    }
}
