//! Real-time mode: the replaying client over a raw RakNet connection to the server on loopback,
//! sending on the wall clock (seconds since the connection opened).

use std::net::SocketAddr;
use std::time::Duration;

use capdiff::names::Names;
use rsf_client::conn::{Connection, Inbound};
use rsf_net::{DisconnectReason, Payload};
use rsf_raknet::{Priority, Reliability};
use tokio::time::{Instant, sleep_until};

use crate::client::{Client, JOIN_TIMEOUT, LINGER, Outcome, queue};
use crate::inject::Inject;
use crate::plan::{Life, Plan};
use crate::server::unix_now;

pub async fn run(
    addr: SocketAddr,
    plan: &Plan,
    life: &Life,
    until: Option<f64>,
    names: &Names,
    injects: &[Inject],
) -> Result<Outcome, String> {
    let mut conn = Connection::open(addr, Duration::from_secs(10))
        .await
        .map_err(|e| format!("connect: {e}"))?;
    let mut c = Client::new(plan, names);
    let queue = queue(plan, life, until, injects);
    let started = Instant::now();
    let at = |secs: f64| started + Duration::from_secs_f64(secs.max(0.0));
    let send = |conn: &Connection, c: &mut Client, raw: Vec<u8>| {
        if let Err(e) = conn.send_raw(raw, Reliability::ReliableOrdered, Priority::Normal) {
            c.out.errors.push(format!("send: {e}"));
        }
    };
    let mut next = 0;
    let mut linger_until: Option<Instant> = None;
    loop {
        let due = queue.get(next).and_then(|&(_, t, a)| c.due(t, a, life)).map(at);
        if next == queue.len() && linger_until.is_none() {
            linger_until = Some(Instant::now() + Duration::from_secs_f64(LINGER));
        }
        let wake = due.or(linger_until).unwrap_or(at(JOIN_TIMEOUT));
        tokio::select! {
            inbound = conn.recv() => match inbound {
                Inbound::Packet(b) => {
                    if let Some(reply) = c.on_packet(&b, started.elapsed().as_secs_f64())? {
                        send(&conn, &mut c, reply);
                    }
                }
                Inbound::Closed(r) => {
                    c.out.kicked.get_or_insert(format!("transport closed: {r:?}"));
                    break;
                }
            },
            _ = sleep_until(wake) => {
                if due.is_some() {
                    if let Some(raw) = c.bytes(queue[next].0, injects, unix_now()) {
                        send(&conn, &mut c, raw);
                    }
                    next += 1;
                } else if linger_until.is_some() {
                    break;
                } else if c.fl_at.is_none() {
                    return Err("no FinishLoading from our server".into());
                }
            }
        }
        if c.out.kicked.is_some() {
            break;
        }
    }
    let bye = DisconnectReason("Disconnected".into()).encode().map_err(|e| e.to_string())?;
    _ = conn.send_raw(bye, Reliability::Reliable, Priority::Immediate);
    tokio::time::sleep(Duration::from_millis(300)).await;
    _ = conn.close().await;
    Ok(c.finish())
}
