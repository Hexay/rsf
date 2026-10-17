mod handshake;

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use bytes::{Bytes, BytesMut};

use crate::conn::Conn;
use crate::reliability::CHANNELS;
use crate::types::{Config, DisconnectReason, Event, Priority};
use crate::wire::datagram::{FLAG_VALID, Reliability};
use crate::wire::offline as o;
use handshake::mtu_at;

const OFFLINE_RETRY: Duration = Duration::from_millis(500);
const ATTEMPTS_PER_MTU: u8 = 4;

enum State {
    Open1 {
        mtu_idx: usize,
        attempts: u8,
        next: Instant,
    },
    Open2 {
        cookie: Option<u32>,
        attempts: u8,
        next: Instant,
    },
    Handshaking(Conn),
    Connected(Conn),
    Closed,
}

/// A network-free RakNet client connection: feed it datagrams and timeouts, drain datagrams and events.
pub struct Client {
    cfg: Config,
    server: SocketAddr,
    server_guid: Option<u64>,
    epoch: Instant,
    started: Instant,
    state: State,
    mtu: u16,
    outbox: VecDeque<Bytes>,
    events: VecDeque<Event>,
}

impl Client {
    pub fn new(cfg: Config, server: SocketAddr, now: Instant) -> Self {
        let mut client = Self {
            mtu: mtu_at(&cfg, 0),
            cfg,
            server,
            server_guid: None,
            epoch: now,
            started: now,
            state: State::Open1 {
                mtu_idx: 0,
                attempts: 0,
                next: now,
            },
            outbox: VecDeque::new(),
            events: VecDeque::new(),
        };
        client.handle_timeout(now);
        client
    }

    pub fn server(&self) -> SocketAddr {
        self.server
    }

    /// The GUID the server named in reply 1. A Rust client pins it and drops other senders.
    pub fn server_guid(&self) -> Option<u64> {
        self.server_guid
    }

    pub fn mtu(&self) -> u16 {
        self.mtu
    }

    pub fn rtt(&self) -> Option<Duration> {
        self.conn().and_then(Conn::rtt)
    }

    pub fn is_connected(&self) -> bool {
        matches!(self.state, State::Connected(_))
    }

    pub fn is_closed(&self) -> bool {
        matches!(self.state, State::Closed)
    }

    fn conn(&self) -> Option<&Conn> {
        match &self.state {
            State::Handshaking(conn) | State::Connected(conn) => Some(conn),
            _ => None,
        }
    }

    fn conn_mut(&mut self) -> Option<&mut Conn> {
        match &mut self.state {
            State::Handshaking(conn) | State::Connected(conn) => Some(conn),
            _ => None,
        }
    }

    /// Queues a message on ordering `channel` (below 32). Returns false if the connection is not
    /// open or the channel does not exist.
    pub fn send(
        &mut self,
        data: Bytes,
        reliability: Reliability,
        channel: u8,
        priority: Priority,
    ) -> bool {
        match &mut self.state {
            State::Connected(conn) if usize::from(channel) < CHANNELS => {
                conn.queue(data, reliability, channel, priority);
                true
            }
            _ => false,
        }
    }

    /// Sends a disconnection notification (if connected) and closes; drain `poll_transmit` once more to send it.
    pub fn close(&mut self, now: Instant) {
        if let State::Connected(conn) = &mut self.state {
            self.outbox.extend(conn.close(now));
        }
        self.fail(DisconnectReason::LocalClose);
    }

    fn fail(&mut self, reason: DisconnectReason) {
        if !self.is_closed() {
            self.state = State::Closed;
            self.events.push_back(Event::Disconnected(reason));
        }
    }

    pub fn poll_event(&mut self) -> Option<Event> {
        self.events.pop_front()
    }

    pub fn poll_transmit(&mut self, now: Instant) -> Option<Bytes> {
        if let Some(d) = self.outbox.pop_front() {
            return Some(d);
        }
        self.conn_mut()?.poll_transmit(now)
    }

    pub fn poll_timeout(&self) -> Option<Instant> {
        match &self.state {
            State::Open1 { next, .. } | State::Open2 { next, .. } => Some(*next),
            State::Handshaking(conn) | State::Connected(conn) => Some(conn.poll_timeout()),
            State::Closed => None,
        }
    }

    pub fn handle_timeout(&mut self, now: Instant) {
        if !self.is_closed()
            && now >= self.started + self.cfg.connect_timeout
            && !self.is_connected()
        {
            return self.fail(DisconnectReason::ConnectTimeout);
        }
        let profile = self.cfg.profile;
        match &mut self.state {
            State::Open1 {
                mtu_idx,
                attempts,
                next,
            } if now >= *next => {
                if *attempts >= ATTEMPTS_PER_MTU && *mtu_idx + 1 < profile.mtu_sizes.len() {
                    *mtu_idx += 1;
                    *attempts = 0;
                }
                *attempts += 1;
                *next = now + OFFLINE_RETRY;
                self.mtu = mtu_at(&self.cfg, *mtu_idx);
                let mut buf = BytesMut::with_capacity(usize::from(self.mtu));
                o::open_connection_request_1(&mut buf, profile.protocol_version, self.mtu);
                self.outbox.push_back(buf.freeze());
            }
            State::Open2 {
                cookie,
                attempts,
                next,
            } if now >= *next => {
                *attempts += 1;
                *next = now + OFFLINE_RETRY;
                let mut buf = BytesMut::with_capacity(64);
                let order = profile.format.byte_order;
                o::open_connection_request_2(
                    &mut buf,
                    order,
                    *cookie,
                    self.server,
                    self.mtu,
                    self.cfg.guid,
                );
                self.outbox.push_back(buf.freeze());
            }
            State::Handshaking(conn) | State::Connected(conn) => {
                if let Err(reason) = conn.handle_timeout(now) {
                    self.fail(reason);
                }
            }
            _ => {}
        }
    }

    pub fn handle_datagram(&mut self, now: Instant, data: Bytes) {
        let Some(&id) = data.first() else { return };
        if self.is_closed() {
            return;
        }
        let result = match self.conn_mut() {
            Some(conn) if id & FLAG_VALID != 0 => conn
                .handle_datagram(now, &data)
                .and_then(|()| self.handle_messages(now)),
            Some(_) => Ok(()),
            None => self
                .handle_offline(now, id, &data)
                .map_err(|e| DisconnectReason::Protocol(e.to_string())),
        };
        if let Err(reason) = result {
            self.fail(reason);
        }
    }
}
