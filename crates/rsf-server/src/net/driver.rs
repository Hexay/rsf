//! The tokio side: runs rsf-raknet's server driver and maps peers to [`ConnId`]s. Game packets
//! pass through untouched; framing and codecs belong to the sim.

use std::collections::HashMap;
use std::io;
use std::net::SocketAddr;

use rsf_raknet::driver::ServerHandle;
use rsf_raknet::{Priority as RakPriority, Profile, Reliability, ServerConfig, ServerEvent};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::oneshot;

use super::{ConnId, NetCommand, NetEvent, Priority, SendInfo, SendMethod};

/// Serves `bind` until `cmds` closes (the sim stopped), then closes every peer. `deliver`
/// returns false once the sim is gone. `ready` gets the bound address or the bind error.
pub async fn run(
    bind: SocketAddr,
    guid: u64,
    deliver: impl Fn(NetEvent) -> bool,
    mut cmds: UnboundedReceiver<NetCommand>,
    ready: oneshot::Sender<io::Result<SocketAddr>>,
) -> io::Result<()> {
    let (handle, mut events) =
        match ServerHandle::bind(bind, ServerConfig::new(guid, Profile::RUST)).await {
            Ok(v) => v,
            Err(e) => {
                _ = ready.send(Err(io::Error::new(e.kind(), e.to_string())));
                return Err(e);
            }
        };
    _ = ready.send(Ok(handle.local_addr()));
    tracing::info!("listening on {}", handle.local_addr());
    let mut peers = Peers::default();
    loop {
        tokio::select! {
            ev = events.recv() => {
                let Some(ev) = ev else { break };
                if let Some(ev) = peers.event(ev)
                    && !deliver(ev)
                {
                    break;
                }
            }
            cmd = cmds.recv() => {
                let Some(cmd) = cmd else { break };
                peers.apply(&handle, cmd);
            }
        }
    }
    handle.shutdown().await
}

#[derive(Default)]
struct Peers {
    next: u64,
    by_addr: HashMap<SocketAddr, ConnId>,
    by_conn: HashMap<ConnId, SocketAddr>,
}

impl Peers {
    fn event(&mut self, ev: ServerEvent) -> Option<NetEvent> {
        match ev {
            ServerEvent::Connected { addr, .. } => {
                self.next += 1;
                let conn = ConnId(self.next);
                self.by_addr.insert(addr, conn);
                self.by_conn.insert(conn, addr);
                Some(NetEvent::Connected { conn, addr })
            }
            ServerEvent::Message(addr, data) => {
                let conn = *self.by_addr.get(&addr)?;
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
        }
    }

    fn apply(&mut self, handle: &ServerHandle, cmd: NetCommand) {
        match cmd {
            NetCommand::Send { conn, data, info } => {
                if let Some(&addr) = self.by_conn.get(&conn) {
                    let (reliability, priority) = rak(info);
                    handle.send(addr, data, reliability, info.channel, priority);
                }
            }
            NetCommand::Close { conn } => {
                if let Some(addr) = self.by_conn.remove(&conn) {
                    self.by_addr.remove(&addr);
                    handle.close(addr);
                }
            }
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
