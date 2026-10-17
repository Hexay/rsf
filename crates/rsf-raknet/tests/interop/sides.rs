//! Our client or server, pumped by hand over a [`Link`] from the test thread.

use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, Instant};

use bytes::Bytes;
use rsf_raknet::{Client, Config, DisconnectReason, Event, Server, ServerConfig, ServerEvent};

use crate::link::Link;

pub struct OurClient {
    pub link: Link,
    pub client: Client,
    pub events: Vec<Event>,
}

impl OurClient {
    pub fn new(server_port: u16, cfg: Config) -> Self {
        let server = SocketAddr::from(([127, 0, 0, 1], server_port));
        Self {
            link: Link::bind(),
            client: Client::new(cfg, server, Instant::now()),
            events: Vec::new(),
        }
    }

    pub fn pump(&mut self) {
        let now = Instant::now();
        for (from, d) in self.link.recv() {
            if from == self.client.server() {
                self.client.handle_datagram(now, d);
            }
        }
        if self.client.poll_timeout().is_some_and(|t| t <= now) {
            self.client.handle_timeout(now);
        }
        while let Some(d) = self.client.poll_transmit(now) {
            self.link.send(self.client.server(), d);
        }
        self.link.flush();
        self.events
            .extend(std::iter::from_fn(|| self.client.poll_event()));
    }

    pub fn messages(&self) -> Vec<Bytes> {
        self.events
            .iter()
            .filter_map(|e| {
                if let Event::Message(m) = e {
                    Some(m.clone())
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn disconnected(&self) -> Option<&DisconnectReason> {
        self.events.iter().find_map(|e| {
            if let Event::Disconnected(r) = e {
                Some(r)
            } else {
                None
            }
        })
    }
}

pub struct OurServer {
    pub link: Link,
    pub server: Server,
    pub events: Vec<ServerEvent>,
}

impl OurServer {
    pub fn new(cfg: ServerConfig) -> Self {
        Self {
            link: Link::bind(),
            server: Server::new(cfg, Instant::now()),
            events: Vec::new(),
        }
    }

    pub fn port(&self) -> u16 {
        self.link.local_addr().port()
    }

    pub fn pump(&mut self) {
        let now = Instant::now();
        for (from, d) in self.link.recv() {
            self.server.handle_datagram(now, from, d);
        }
        self.server.handle_timeout(now);
        while let Some((to, d)) = self.server.poll_transmit(now) {
            self.link.send(to, d);
        }
        self.link.flush();
        self.events
            .extend(std::iter::from_fn(|| self.server.poll_event()));
    }

    /// The first connected peer: `(address, guid, mtu)`.
    pub fn connected(&self) -> Option<(SocketAddr, u64, u16)> {
        self.events.iter().find_map(|e| match *e {
            ServerEvent::Connected { addr, guid, mtu } => Some((addr, guid, mtu)),
            _ => None,
        })
    }

    pub fn messages(&self) -> Vec<Bytes> {
        self.events
            .iter()
            .filter_map(|e| {
                if let ServerEvent::Message(_, m) = e {
                    Some(m.clone())
                } else {
                    None
                }
            })
            .collect()
    }

    pub fn disconnected(&self) -> Option<&DisconnectReason> {
        self.events.iter().find_map(|e| {
            if let ServerEvent::Disconnected(_, r) = e {
                Some(r)
            } else {
                None
            }
        })
    }
}

/// Runs `step` until it returns true (`Some(elapsed)`) or `secs` pass (`None`).
pub fn poll_until(secs: u64, mut step: impl FnMut() -> bool) -> Option<Duration> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(secs) {
        if step() {
            return Some(start.elapsed());
        }
        std::thread::sleep(Duration::from_micros(500));
    }
    None
}

/// [`poll_until`], panicking on timeout.
pub fn wait(what: &str, secs: u64, step: impl FnMut() -> bool) -> Duration {
    poll_until(secs, step).unwrap_or_else(|| panic!("timed out after {secs} s waiting for {what}"))
}

/// A port nothing listens on right now, for the native server.
pub fn free_port() -> u16 {
    UdpSocket::bind("127.0.0.1:0")
        .and_then(|s| s.local_addr())
        .expect("ephemeral port")
        .port()
}
