//! Beats seen in vanilla's own messages. docs/net/replay/SESSIONS.md § Heartbeat phase.

use std::collections::{HashMap, HashSet};

use capdiff::names::Names;
use capdiff::session::{Pkt, Session};
use rsf_net::{Direction, Packet};
use rsf_proto::generated::protobuf::{Item, UpdateItemContainer};
use rsf_proto::{Limits, Message};
use rsf_server::clocks::grid::half_step;

use super::{Bound, frame_before};
use crate::clock_ticks::Rec;

/// `InventoryUpdate`'s longest repeat, `0.1f * Random.Range(0.99f, 1.01f)`.
const TICK: f64 = 0.101;

/// A container's latest send.
struct Sent {
    t: f64,
    items: Vec<Item>,
    /// An item of the send before it is gone.
    lost: bool,
}

/// The beats behind `s`'s resends; `start`: its second 0 on the clock of `frames`, `anchor`: that clock − `Time.time`.
pub fn bounds(s: &Session, start: f64, anchor: f64, clocks: &[Rec], frames: &[f64], names: &Names) -> Vec<Bound> {
    let own_runs = clocks.iter().filter(|r| r.clock == "inventory" && r.user == Some(s.userid));
    let mut runs: Vec<f32> = own_runs.filter_map(|r| r.tt.map(f32::from_bits)).collect();
    runs.sort_by(f32::total_cmp);
    let Some(own) = s.own_id else { return Vec::new() };
    let update = names.id_of("updateditemcontainer");
    let is_update = |entity: u64, id: u32| entity == own && Some(id) == update;
    resends(&s.packets, is_update).into_iter().filter_map(|p| bound(start + p.t, p.send_time, anchor, &runs, frames)).collect()
}

/// The beat behind a container sent at `t` in the frame at `Time.time` `frame`: due by that frame's start, however long the
/// frame took to send it (accept-boats-v4 #52: 85 ms), and after the player's recorded run (`runs`) before it, which would have sent it.
fn bound(t: f64, frame: Option<f32>, anchor: f64, runs: &[f32], frames: &[f64]) -> Option<Bound> {
    let (to, rounding) = frame.map_or((t, 0.0), |f| (f64::from(f) + anchor, half_step(f)));
    let k = frame.and_then(|f| runs.binary_search_by(|r| r.total_cmp(&f)).ok());
    if let Some(&before) = k.and_then(|k| runs[..k].iter().rfind(|&&r| r < runs[k])) {
        return Some(Bound { from: f64::from(before) - half_step(before) + anchor, to: to + rounding });
    }
    Some(Bound { from: frame_before(frames, to, frame.is_some())? - TICK, to: to + rounding })
}

/// When a container that had lost an item went out again unchanged, with no command of the player's in between.
fn resends(packets: &[Pkt], is_update: impl Fn(u64, u32) -> bool) -> Vec<&Pkt> {
    let mut last: HashMap<i32, Sent> = HashMap::new();
    let mut command = f64::NEG_INFINITY;
    let mut out = Vec::new();
    for p in packets {
        if p.dir == Direction::ClientToServer {
            if !matches!(p.packet(), Some(Packet::Tick(_))) {
                command = p.t;
            }
            continue;
        }
        let Some(Packet::RpcMessage(r)) = p.packet() else { continue };
        if !is_update(r.entity, r.name_id) {
            continue;
        }
        let Ok(u) = UpdateItemContainer::decode(&r.args, Limits::NONE) else { continue };
        let items: Vec<Item> = u.container.into_iter().flat_map(|c| c.contents).collect();
        let before = last.get(&u.r#type);
        if let Some(b) = before.filter(|b| b.lost && b.items == items && command < b.t && p.t - b.t < super::PERIOD + TICK) {
            out.push(p);
            tracing::debug!("heartbeat: container {} resent {:.3}s after its loss", u.r#type, p.t - b.t);
        }
        let kept: HashSet<u64> = items.iter().map(|i| i.uid.0).collect();
        let lost = before.is_some_and(|b| b.items.iter().any(|i| !kept.contains(&i.uid.0)));
        last.insert(u.r#type, Sent { t: p.t, items, lost });
    }
    out
}

#[cfg(test)]
pub mod tests {
    use std::sync::Arc;

    use rsf_net::RpcMessage;
    use rsf_proto::generated::global::ItemId;
    use rsf_proto::generated::protobuf::ItemContainer;

    use super::*;

    fn rpc(t: f64, dir: Direction, args: Vec<u8>) -> Pkt {
        let decoded = Some(Arc::new(Packet::RpcMessage(Box::new(RpcMessage { entity: 7, name_id: 1, args }))));
        Pkt { t, dir, ty: String::new(), len: 0, raw: Vec::new(), decoded, shared: false, label: String::new(), unheard: false, frame_t: None, frame_time: None, frame_stamped: false, send_time: None, conn: 0 }
    }

    /// Player 7's belt, sent at `t`.
    pub fn belt(t: f64, uids: &[u64], temperature: f32) -> Pkt {
        let contents = uids.iter().map(|&u| Item { uid: ItemId(u), ..Default::default() }).collect();
        let u = UpdateItemContainer { r#type: 1, container: vec![ItemContainer { contents, temperature, ..Default::default() }] };
        rpc(t, Direction::ServerToClient, u.to_bytes().unwrap_or_else(|e| panic!("{e:?}")))
    }

    fn command(t: f64) -> Pkt {
        rpc(t, Direction::ClientToServer, Vec::new())
    }

    fn found(packets: &[Pkt]) -> Vec<f64> {
        resends(packets, |entity, id| (entity, id) == (7, 1)).iter().map(|p| p.t).collect()
    }

    #[test]
    fn a_container_sent_late_in_a_long_frame_puts_its_beat_before_the_frame() {
        let (frames, anchor) = ([51.0, 51.125, 51.25], -10.0);
        let late = |runs: &[f32]| bound(51.21, Some(61.125), anchor, runs, &frames).unwrap_or_else(|| panic!("no bound"));
        let after_run = late(&[60.9, 61.03125, 61.125]);
        assert!((after_run.from - 51.03125).abs() < 1e-5 && (after_run.to - 51.125).abs() < 1e-5, "{after_run:?}");
        let b = late(&[60.9, 61.03125]);
        assert!((b.to - 51.125).abs() < 1e-5, "{b:?}");
        assert!((b.from - (51.0 - TICK)).abs() < 1e-9, "{b:?}");
        assert_eq!(bound(51.21, None, anchor, &[], &frames), Some(Bound { from: 51.0 - TICK, to: 51.21 }));
    }

    /// accept-boats-v5 #37: the placed item's slot goes at the first tick, the belt goes out again at the first tick after the beat.
    #[test]
    fn a_belt_that_lost_an_item_and_goes_out_again_shows_a_beat() {
        assert_eq!(found(&[belt(1.0, &[1, 2], 20.0), command(1.9), belt(2.0, &[1], 20.0), belt(2.9, &[1], 20.1)]), [2.9]);
    }

    #[test]
    fn a_resend_something_else_can_explain_shows_none() {
        assert!(found(&[belt(1.0, &[1], 20.0), belt(2.0, &[1], 20.0), belt(2.9, &[1], 20.1)]).is_empty(), "nothing went");
        assert!(found(&[belt(1.0, &[1, 2], 20.0), belt(2.0, &[1], 20.0), command(2.5), belt(2.9, &[1], 20.1)]).is_empty(), "a command between");
        assert!(found(&[belt(1.0, &[1, 2], 20.0), belt(2.0, &[1], 20.0), belt(3.2, &[1], 20.1)]).is_empty(), "past the next beat");
        assert!(found(&[belt(1.0, &[1, 2], 20.0), belt(2.0, &[1], 20.0), belt(2.9, &[1, 3], 20.1)]).is_empty(), "other contents");
    }
}
