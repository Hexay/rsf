//! The transport: an `rsf-raknet` client on `Profile::RUST`, carrying one game packet per message.

use std::net::SocketAddr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use rsf_net::Payload;
use rsf_raknet::driver::ClientHandle;
use rsf_raknet::{Config, DisconnectReason, Event, Priority, Profile, Reliability};
use tokio::sync::mpsc::UnboundedReceiver;
use tracing::info;

use crate::error::{ClientError, Result};
use crate::target::check_target;

pub enum Inbound {
    Packet(Bytes),
    Closed(DisconnectReason),
}

pub struct Connection {
    handle: ClientHandle,
    events: UnboundedReceiver<Event>,
}

impl Connection {
    /// RakNet-connects to a loopback `server`; game traffic starts with the server's
    /// RequestUserInformation.
    pub async fn open(server: SocketAddr, timeout: Duration) -> Result<Self> {
        let server = check_target(server)?;
        let (handle, mut events) =
            ClientHandle::connect(server, Config::new(guid(), Profile::RUST)).await?;
        let first = tokio::time::timeout(timeout, events.recv())
            .await
            .map_err(|_| ClientError::Timeout("RakNet connect"))?;
        match first {
            Some(Event::Connected { mtu }) => info!(%server, mtu, "raknet connected"),
            Some(Event::Disconnected(r)) => {
                return Err(ClientError::Transport(format!("connect failed: {r:?}")));
            }
            Some(Event::Message(_)) => {
                return Err(ClientError::Transport("message before connect".into()));
            }
            None => return Err(ClientError::Transport("driver stopped".into())),
        }
        Ok(Self { handle, events })
    }

    /// `SendMethod.Reliable` (RakNet RELIABLE_ORDERED, channel 0), the game's default.
    pub fn send<P: Payload>(&self, p: &P) -> Result<()> {
        self.send_raw(p.encode()?, Reliability::ReliableOrdered, Priority::Normal)
    }

    pub fn send_raw(
        &self,
        packet: Vec<u8>,
        reliability: Reliability,
        priority: Priority,
    ) -> Result<()> {
        if self
            .handle
            .send(Bytes::from(packet), reliability, 0, priority)
        {
            Ok(())
        } else {
            Err(ClientError::Transport("driver stopped".into()))
        }
    }

    pub async fn recv(&mut self) -> Inbound {
        loop {
            match self.events.recv().await {
                Some(Event::Message(b)) => return Inbound::Packet(b),
                Some(Event::Connected { .. }) => continue,
                Some(Event::Disconnected(r)) => return Inbound::Closed(r),
                None => {
                    return Inbound::Closed(DisconnectReason::Protocol("driver stopped".into()));
                }
            }
        }
    }

    /// RakNet close (disconnection notification), then waits for the driver to finish.
    pub async fn close(self) -> Result<()> {
        self.handle.close();
        self.handle.shutdown().await?;
        Ok(())
    }
}

/// RakNet GUIDs only need to differ between peers; time ^ pid is enough on one machine.
fn guid() -> u64 {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    nanos ^ (u64::from(std::process::id()) << 32)
}
