//! The replaying client: a raw RakNet connection that answers the handshake with vanilla's own
//! GiveUserInformation and Ready, then re-sends the life's client packets on vanilla's timeline,
//! anchored at our Ready and our FinishLoading, remapping ids from what each side has revealed.

use std::net::SocketAddr;
use std::time::Duration;

use capdiff::names::Names;
use rsf_client::conn::{Connection, Inbound};
use rsf_net::{DisconnectReason, Direction, GiveUserInformation, PROTOCOL, Packet, Payload};
use rsf_raknet::{Priority, Reliability};
use tokio::time::{Instant, sleep_until};

use crate::plan::{Life, Plan};
use crate::rewrite::{Ctx, Rewriter};
use crate::server::unix_now;
use crate::view::View;

/// Responses still collected after the last replayed packet.
const LINGER: Duration = Duration::from_secs(3);
const JOIN_TIMEOUT: Duration = Duration::from_secs(90);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Anchor {
    Ready,
    FinishLoading,
}

/// One replayed client packet: vanilla's index and our send time (unix seconds).
#[derive(Debug, Clone)]
pub struct Sent {
    pub index: usize,
    pub at: f64,
}

pub struct Outcome {
    pub sent: Vec<Sent>,
    pub kicked: Option<String>,
    pub remap: crate::remap::Remap,
    pub errors: Vec<String>,
}

struct Driver<'a> {
    plan: &'a Plan,
    names: &'a Names,
    conn: Connection,
    van: View,
    ours: View,
    rw: Rewriter,
    /// Next vanilla packet index not yet fed to the vanilla view / tick baseline.
    cursor: usize,
    ready_at: Option<Instant>,
    fl_at: Option<Instant>,
    out: Outcome,
}

pub async fn run(addr: SocketAddr, plan: &Plan, life: &Life, until: Option<f64>, names: &Names) -> Result<Outcome, String> {
    let conn = Connection::open(addr, Duration::from_secs(10))
        .await
        .map_err(|e| format!("connect: {e}"))?;
    let userid = plan.session.userid;
    let mut d = Driver {
        plan,
        names,
        conn,
        van: View::new(userid),
        ours: View::new(userid),
        rw: Rewriter::default(),
        cursor: 0,
        ready_at: None,
        fl_at: None,
        out: Outcome { sent: Vec::new(), kicked: None, remap: Default::default(), errors: Vec::new() },
    };
    let queue: Vec<(usize, Anchor)> = plan
        .join
        .iter()
        .map(|&i| (i, Anchor::Ready))
        .chain(plan.life_packets(life, until).into_iter().map(|i| (i, Anchor::FinishLoading)))
        .collect();
    let started = Instant::now();
    let mut next = 0;
    let mut linger_until: Option<Instant> = None;
    loop {
        let due = queue.get(next).and_then(|&(i, a)| d.due(i, a, life));
        if next == queue.len() && linger_until.is_none() {
            linger_until = Some(Instant::now() + LINGER);
        }
        let wake = due.or(linger_until).unwrap_or(started + JOIN_TIMEOUT);
        tokio::select! {
            inbound = d.conn.recv() => match inbound {
                Inbound::Packet(b) => d.on_packet(&b)?,
                Inbound::Closed(r) => {
                    d.out.kicked.get_or_insert(format!("transport closed: {r:?}"));
                    break;
                }
            },
            _ = sleep_until(wake) => {
                if due.is_some() {
                    let (i, _) = queue[next];
                    d.send(i);
                    next += 1;
                } else if linger_until.is_some() {
                    break;
                } else if d.fl_at.is_none() {
                    return Err("no FinishLoading from our server".into());
                }
            }
        }
        if d.out.kicked.is_some() {
            break;
        }
    }
    let bye = DisconnectReason("Disconnected".into()).encode().map_err(|e| e.to_string())?;
    _ = d.conn.send_raw(bye, Reliability::Reliable, Priority::Immediate);
    tokio::time::sleep(Duration::from_millis(300)).await;
    _ = d.conn.close().await;
    d.out.remap = std::mem::take(&mut d.rw.remap);
    Ok(d.out)
}

impl Driver<'_> {
    fn due(&self, i: usize, a: Anchor, life: &Life) -> Option<Instant> {
        let t = self.plan.session.packets[i].t;
        let (anchor, base) = match a {
            Anchor::Ready => (self.ready_at.filter(|_| self.ours.own.is_some())?, self.plan.ready),
            Anchor::FinishLoading => (self.fl_at?, life.finish_loading),
        };
        Some(anchor + Duration::from_secs_f64((t - base).max(0.0)))
    }

    fn on_packet(&mut self, b: &[u8]) -> Result<(), String> {
        let Ok(p) = Packet::decode(Direction::ServerToClient, b) else {
            return Ok(());
        };
        self.ours.feed(&p, self.names);
        match &p {
            Packet::RequestUserInformation(_) => self.send_first(|p| matches!(p, Packet::GiveUserInformation(_)))?,
            Packet::Approved(_) => {
                self.send_first(|p| matches!(p, Packet::Ready(_)))?;
                self.ready_at = Some(Instant::now());
            }
            Packet::RpcMessage(r)
                if Some(r.entity) == self.ours.own && self.names.get(r.name_id) == "finishloading" =>
            {
                self.fl_at.get_or_insert_with(Instant::now);
            }
            Packet::DisconnectReason(r) => self.out.kicked = Some(r.0.clone()),
            _ => {}
        }
        Ok(())
    }

    fn send_first(&mut self, f: impl Fn(&Packet) -> bool) -> Result<(), String> {
        let p = self.plan.packet_by_type(f).ok_or("vanilla handshake packet missing")?;
        let raw = match &p.packet {
            Some(Packet::GiveUserInformation(u)) => with_our_protocol(u)?,
            _ => p.raw.clone(),
        };
        self.conn
            .send_raw(raw, Reliability::ReliableOrdered, Priority::Normal)
            .map_err(|e| e.to_string())
    }

    /// Feeds vanilla's stream up to packet `i`, then sends `i` rewritten.
    fn send(&mut self, i: usize) {
        let pk = &self.plan.session.packets;
        while self.cursor < i {
            let p = &pk[self.cursor];
            match (&p.packet, p.dir) {
                (Some(Packet::Tick(body)), Direction::ClientToServer) => self.rw.skip_tick(body),
                (Some(q), Direction::ServerToClient) => self.van.feed(q, self.names),
                _ => {}
            }
            self.cursor += 1;
        }
        self.cursor = i + 1;
        let p = &pk[i];
        let cx = Ctx { van: &self.van, ours: &self.ours, names: self.names };
        match self.rw.rewrite(&p.raw, p.packet.as_ref(), &cx) {
            Ok(raw) => {
                if let Err(e) = self.conn.send_raw(raw, Reliability::ReliableOrdered, Priority::Normal) {
                    self.out.errors.push(format!("send #{i}: {e}"));
                }
                self.out.sent.push(Sent { index: i, at: unix_now() });
            }
            Err(e) => self.out.errors.push(format!("#{i} {}: {e}", p.label)),
        }
    }
}

/// Vanilla's GiveUserInformation with our network protocol, so a session recorded on another
/// build (2634 before 26139947) still joins; everything else is vanilla's bytes.
fn with_our_protocol(u: &GiveUserInformation) -> Result<Vec<u8>, String> {
    GiveUserInformation { protocol: PROTOCOL, ..u.clone() }
        .encode()
        .map_err(|e| e.to_string())
}
