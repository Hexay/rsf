//! Runs a [`Server`] or [`Client`] on a tokio UDP socket in a spawned task. Talk to it through
//! the handle; events arrive on the receiver. Dropping the handle closes every connection.

mod run;

use std::io;
use std::net::SocketAddr;
use std::time::Instant;

use bytes::Bytes;
use tokio::net::UdpSocket;
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::task::JoinHandle;

use run::{ClientCommand, ClientEndpoint, ServerCommand, ServerEndpoint};

use crate::{Client, Config, Event, Priority, Reliability, Server, ServerConfig, ServerEvent};

pub struct ServerHandle {
    local_addr: SocketAddr,
    cmds: UnboundedSender<ServerCommand>,
    task: JoinHandle<io::Result<()>>,
}

impl ServerHandle {
    /// Binds `addr` (port 0 for an ephemeral one) and starts serving. Needs a tokio runtime.
    pub async fn bind(
        addr: SocketAddr,
        cfg: ServerConfig,
    ) -> io::Result<(Self, UnboundedReceiver<ServerEvent>)> {
        let socket = UdpSocket::bind(addr).await?;
        let local_addr = socket.local_addr()?;
        let (cmds, cmd_rx) = mpsc::unbounded_channel();
        let (event_tx, events) = mpsc::unbounded_channel();
        let ep = ServerEndpoint {
            server: Server::new(cfg, Instant::now()),
            done: false,
        };
        let task = tokio::spawn(run::run(socket, ep, cmd_rx, event_tx));
        Ok((
            Self {
                local_addr,
                cmds,
                task,
            },
            events,
        ))
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local_addr
    }

    /// Returns false once the server task has stopped. See [`Server::send`].
    pub fn send(
        &self,
        peer: SocketAddr,
        data: Bytes,
        reliability: Reliability,
        channel: u8,
        priority: Priority,
    ) -> bool {
        self.cmds
            .send(ServerCommand::Send {
                peer,
                data,
                reliability,
                channel,
                priority,
            })
            .is_ok()
    }

    pub fn close(&self, peer: SocketAddr) {
        _ = self.cmds.send(ServerCommand::Close(peer));
    }

    /// See [`Server::send_unconnected`].
    pub fn send_unconnected(&self, to: SocketAddr, data: Bytes) {
        _ = self.cmds.send(ServerCommand::SendUnconnected(to, data));
    }

    /// Closes every connection and waits for the task, returning its socket error if it had one.
    pub async fn shutdown(self) -> io::Result<()> {
        drop(self.cmds);
        self.task.await.map_err(io::Error::other)?
    }
}

pub struct ClientHandle {
    cmds: UnboundedSender<ClientCommand>,
    task: JoinHandle<io::Result<()>>,
}

impl ClientHandle {
    /// Starts connecting to `server` from an ephemeral port. Needs a tokio runtime.
    pub async fn connect(
        server: SocketAddr,
        cfg: Config,
    ) -> io::Result<(Self, UnboundedReceiver<Event>)> {
        let local = if server.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        };
        let socket = UdpSocket::bind(local).await?;
        let (cmds, cmd_rx) = mpsc::unbounded_channel();
        let (event_tx, events) = mpsc::unbounded_channel();
        let ep = ClientEndpoint {
            client: Client::new(cfg, server, Instant::now()),
        };
        let task = tokio::spawn(run::run(socket, ep, cmd_rx, event_tx));
        Ok((Self { cmds, task }, events))
    }

    /// Returns false once the client task has stopped. See [`Client::send`].
    pub fn send(
        &self,
        data: Bytes,
        reliability: Reliability,
        channel: u8,
        priority: Priority,
    ) -> bool {
        self.cmds
            .send(ClientCommand::Send {
                data,
                reliability,
                channel,
                priority,
            })
            .is_ok()
    }

    /// Sends a disconnection notification; the task ends after the `Disconnected` event.
    pub fn close(&self) {
        _ = self.cmds.send(ClientCommand::Close);
    }

    /// Closes the connection if it is still open and waits for the task, returning its socket
    /// error if it had one.
    pub async fn shutdown(self) -> io::Result<()> {
        drop(self.cmds);
        self.task.await.map_err(io::Error::other)?
    }
}
