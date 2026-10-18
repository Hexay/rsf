use std::io;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use bytes::Bytes;
use tokio::net::UdpSocket;
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender};

use crate::{Client, Event, Priority, Reliability, Server, ServerEvent};

/// Larger than any MTU a profile grants.
const RECV_BUF: usize = 2048;
/// How long to sleep when the state machine has no timer at all.
const IDLE: Duration = Duration::from_secs(1);

/// What the socket loop needs from a [`Server`] or [`Client`].
pub(super) trait Endpoint {
    type Event: Send + 'static;
    type Command: Send + 'static;
    fn handle_datagram(&mut self, now: Instant, from: SocketAddr, data: Bytes);
    fn handle_timeout(&mut self, now: Instant);
    fn poll_transmit(&mut self, now: Instant) -> Option<(SocketAddr, Bytes)>;
    fn poll_timeout(&self) -> Option<Instant>;
    fn poll_event(&mut self) -> Option<Self::Event>;
    fn apply(&mut self, now: Instant, cmd: Self::Command);
    /// The handle is gone: say goodbye to everyone.
    fn shutdown(&mut self, now: Instant);
    fn is_done(&self) -> bool;
}

pub enum ServerCommand {
    Send {
        peer: SocketAddr,
        data: Bytes,
        reliability: Reliability,
        channel: u8,
        priority: Priority,
    },
    Close(SocketAddr),
    SendUnconnected(SocketAddr, Bytes),
}

pub enum ClientCommand {
    Send {
        data: Bytes,
        reliability: Reliability,
        channel: u8,
        priority: Priority,
    },
    Close,
}

pub(super) struct ServerEndpoint {
    pub server: Server,
    pub done: bool,
}

impl Endpoint for ServerEndpoint {
    type Event = ServerEvent;
    type Command = ServerCommand;
    fn handle_datagram(&mut self, now: Instant, from: SocketAddr, data: Bytes) {
        self.server.handle_datagram(now, from, data);
    }
    fn handle_timeout(&mut self, now: Instant) {
        self.server.handle_timeout(now);
    }
    fn poll_transmit(&mut self, now: Instant) -> Option<(SocketAddr, Bytes)> {
        self.server.poll_transmit(now)
    }
    fn poll_timeout(&self) -> Option<Instant> {
        self.server.poll_timeout()
    }
    fn poll_event(&mut self) -> Option<ServerEvent> {
        self.server.poll_event()
    }
    fn apply(&mut self, now: Instant, cmd: ServerCommand) {
        match cmd {
            ServerCommand::Send {
                peer,
                data,
                reliability,
                channel,
                priority,
            } => {
                self.server.send(peer, data, reliability, channel, priority);
            }
            ServerCommand::Close(peer) => self.server.close(peer, now),
            ServerCommand::SendUnconnected(to, data) => self.server.send_unconnected(to, data),
        }
    }
    fn shutdown(&mut self, now: Instant) {
        let peers: Vec<SocketAddr> = self.server.peers().collect();
        for peer in peers {
            self.server.close(peer, now);
        }
        self.done = true;
    }
    fn is_done(&self) -> bool {
        self.done
    }
}

pub(super) struct ClientEndpoint {
    pub client: Client,
}

impl Endpoint for ClientEndpoint {
    type Event = Event;
    type Command = ClientCommand;
    fn handle_datagram(&mut self, now: Instant, from: SocketAddr, data: Bytes) {
        if from == self.client.server() {
            self.client.handle_datagram(now, data);
        }
    }
    fn handle_timeout(&mut self, now: Instant) {
        self.client.handle_timeout(now);
    }
    fn poll_transmit(&mut self, now: Instant) -> Option<(SocketAddr, Bytes)> {
        self.client
            .poll_transmit(now)
            .map(|d| (self.client.server(), d))
    }
    fn poll_timeout(&self) -> Option<Instant> {
        self.client.poll_timeout()
    }
    fn poll_event(&mut self) -> Option<Event> {
        self.client.poll_event()
    }
    fn apply(&mut self, now: Instant, cmd: ClientCommand) {
        match cmd {
            ClientCommand::Send {
                data,
                reliability,
                channel,
                priority,
            } => {
                self.client.send(data, reliability, channel, priority);
            }
            ClientCommand::Close => self.client.close(now),
        }
    }
    fn shutdown(&mut self, now: Instant) {
        self.client.close(now);
    }
    fn is_done(&self) -> bool {
        self.client.is_closed()
    }
}

/// Owns the socket and the state machine until the endpoint is done or the socket fails.
pub(super) async fn run<E: Endpoint>(
    socket: UdpSocket,
    mut ep: E,
    mut cmds: UnboundedReceiver<E::Command>,
    events: UnboundedSender<E::Event>,
) -> io::Result<()> {
    let mut buf = vec![0u8; RECV_BUF];
    let mut handle_gone = false;
    loop {
        let now = Instant::now();
        while let Some((to, d)) = ep.poll_transmit(now) {
            // UDP send errors are per datagram (unreachable host, full buffer): RakNet resends.
            _ = socket.send_to(&d, to).await;
        }
        while let Some(ev) = ep.poll_event() {
            _ = events.send(ev);
        }
        if ep.is_done() {
            return Ok(());
        }
        let deadline = ep.poll_timeout().unwrap_or(now + IDLE);
        tokio::select! {
            r = socket.recv_from(&mut buf) => match r {
                Ok((n, from)) => ep.handle_datagram(Instant::now(), from, Bytes::copy_from_slice(&buf[..n])),
                // Windows reports an ICMP port-unreachable for an earlier send as a reset here.
                Err(e) if e.kind() == io::ErrorKind::ConnectionReset => {}
                Err(e) => return Err(e),
            },
            cmd = cmds.recv(), if !handle_gone => match cmd {
                Some(cmd) => ep.apply(Instant::now(), cmd),
                None => {
                    handle_gone = true;
                    ep.shutdown(Instant::now());
                }
            },
            () = tokio::time::sleep_until(deadline.into()) => ep.handle_timeout(Instant::now()),
        }
    }
}
