//! The tokio side: runs rsf-raknet's server driver and maps peers to [`ConnId`]s. Game packets
//! pass through untouched; framing and codecs belong to the sim.

use std::collections::HashMap;
use std::io;
use std::net::SocketAddr;

use bytes::Bytes;
use rsf_raknet::driver::ServerHandle;
use rsf_raknet::{Priority as RakPriority, Profile, Reliability, ServerConfig, ServerEvent};
use tokio::net::UdpSocket;
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::oneshot;

use super::capture::Capture;
use super::query::Responder;
use super::{ConnId, NetCommand, NetEvent, Priority, SendInfo, SendMethod};

/// What the net thread does besides RakNet.
#[derive(Default)]
pub struct Extras {
    pub capture: Option<Capture>,
    pub query: Option<Responder>,
    /// 0: queries share the game port (vanilla's `server.queryport 0`).
    pub query_port: u16,
}

/// Serves `bind` until `cmds` closes (the sim stopped), then closes every peer. `deliver`
/// returns false once the sim is gone. `ready` gets the bound address or the bind error.
pub async fn run(
    bind: SocketAddr,
    guid: u64,
    deliver: impl Fn(NetEvent) -> bool,
    mut cmds: UnboundedReceiver<NetCommand>,
    ready: oneshot::Sender<io::Result<SocketAddr>>,
    extras: Extras,
) -> io::Result<()> {
    let mut cfg = ServerConfig::new(guid, Profile::RUST);
    cfg.pass_connectionless = extras.query.is_some() && extras.query_port == 0;
    let bound = async {
        let raknet = ServerHandle::bind(bind, cfg).await?;
        let query = match (&extras.query, extras.query_port) {
            (Some(_), port) if port != 0 => {
                Some(UdpSocket::bind(SocketAddr::new(bind.ip(), port)).await?)
            }
            _ => None,
        };
        io::Result::Ok((raknet, query))
    };
    let ((handle, mut events), query_socket) = match bound.await {
        Ok(v) => v,
        Err(e) => {
            _ = ready.send(Err(io::Error::new(e.kind(), e.to_string())));
            return Err(e);
        }
    };
    _ = ready.send(Ok(handle.local_addr()));
    tracing::info!("listening on {}", handle.local_addr());
    if extras.query.is_some() {
        let on = query_socket
            .as_ref()
            .and_then(|s| s.local_addr().ok())
            .unwrap_or(handle.local_addr());
        tracing::info!("answering Steam A2S_INFO queries on {on}");
    }
    let mut peers = Peers {
        capture: extras.capture,
        ..Peers::default()
    };
    let mut buf = vec![0u8; 1500];
    loop {
        tokio::select! {
            ev = events.recv() => {
                let Some(ev) = ev else { break };
                if let ServerEvent::Unconnected(from, data) = &ev {
                    if let Some(r) = extras.query.as_ref().and_then(|q| q.respond(*from, data, peers.count())) {
                        handle.send_unconnected(*from, Bytes::from(r));
                    }
                } else if let Some(ev) = peers.event(ev)
                    && !deliver(ev)
                {
                    break;
                }
            }
            r = recv(query_socket.as_ref(), &mut buf) => {
                if let (Ok((n, from)), Some(q), Some(s)) = (r, &extras.query, &query_socket)
                    && let Some(reply) = q.respond(from, &buf[..n], peers.count())
                {
                    _ = s.send_to(&reply, from).await;
                }
            }
            cmd = cmds.recv() => {
                let Some(cmd) = cmd else { break };
                peers.apply(&handle, cmd);
            }
        }
        if events.is_empty()
            && cmds.is_empty()
            && let Some(c) = &mut peers.capture
        {
            c.flush();
        }
    }
    if let Some(c) = &mut peers.capture {
        c.flush();
    }
    handle.shutdown().await
}

/// Pending forever without a separate query socket.
async fn recv(s: Option<&UdpSocket>, buf: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
    match s {
        Some(s) => s.recv_from(buf).await,
        None => std::future::pending().await,
    }
}

#[derive(Default)]
struct Peers {
    next: u64,
    by_addr: HashMap<SocketAddr, ConnId>,
    /// Address and RakNet GUID.
    by_conn: HashMap<ConnId, (SocketAddr, u64)>,
    capture: Option<Capture>,
}

impl Peers {
    /// Connected transports, the query's player count [inferred: vanilla counts active players].
    fn count(&self) -> u32 {
        self.by_conn.len() as u32
    }

    fn event(&mut self, ev: ServerEvent) -> Option<NetEvent> {
        match ev {
            ServerEvent::Connected { addr, guid, .. } => {
                self.next += 1;
                let conn = ConnId(self.next);
                self.by_addr.insert(addr, conn);
                self.by_conn.insert(conn, (addr, guid));
                Some(NetEvent::Connected { conn, addr })
            }
            ServerEvent::Message(addr, data) => {
                let conn = *self.by_addr.get(&addr)?;
                self.record(conn, "in", &data);
                Some(NetEvent::Message { conn, data })
            }
            ServerEvent::Disconnected(addr, reason) => {
                let conn = self.by_addr.remove(&addr)?;
                self.by_conn.remove(&conn);
                Some(NetEvent::Disconnected {
                    conn,
                    reason: format!("{reason:?}"),
                })
            }
            ServerEvent::Unconnected(..) => None,
        }
    }

    fn apply(&mut self, handle: &ServerHandle, cmd: NetCommand) {
        match cmd {
            NetCommand::Send { conn, data, info } => {
                if let Some(&(addr, _)) = self.by_conn.get(&conn) {
                    self.record(conn, "out", &data);
                    let (reliability, priority) = rak(info);
                    handle.send(addr, data, reliability, info.channel, priority);
                }
            }
            NetCommand::Close { conn } => {
                if let Some((addr, _)) = self.by_conn.remove(&conn) {
                    self.by_addr.remove(&addr);
                    handle.close(addr);
                }
            }
        }
    }

    fn record(&mut self, conn: ConnId, dir: &str, data: &[u8]) {
        if let (Some(c), Some(&(_, guid))) = (&mut self.capture, self.by_conn.get(&conn)) {
            c.record(guid, dir, data);
        }
    }
}

/// `Raknet.Peer` send mapping (research/08 §2.2).
fn rak(info: SendInfo) -> (Reliability, RakPriority) {
    let reliability = match info.method {
        SendMethod::Reliable => Reliability::ReliableOrdered,
        SendMethod::ReliableUnordered => Reliability::Reliable,
        SendMethod::Unreliable => Reliability::Unreliable,
    };
    let priority = match info.priority {
        Priority::Normal => RakPriority::Normal,
        Priority::Immediate => RakPriority::Immediate,
    };
    (reliability, priority)
}
