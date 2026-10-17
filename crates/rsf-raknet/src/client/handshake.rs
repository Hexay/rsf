//! The client's side of the two open-connection rounds and the connection request.

use std::time::Instant;

use super::{Client, State};
use crate::conn::{Conn, ConnConfig};
use crate::types::{Config, DisconnectReason, Event, Priority};
use crate::wire::datagram::Reliability;
use crate::wire::{WireError, connected as c, offline as o};

impl Client {
    pub(super) fn handle_offline(
        &mut self,
        now: Instant,
        id: u8,
        data: &[u8],
    ) -> Result<(), WireError> {
        let order = self.cfg.profile.format.byte_order;
        let reason = match id {
            o::ID_INCOMPATIBLE_PROTOCOL_VERSION => DisconnectReason::IncompatibleProtocol,
            o::ID_ALREADY_CONNECTED => DisconnectReason::AlreadyConnected,
            o::ID_NO_FREE_INCOMING_CONNECTIONS => DisconnectReason::ServerFull,
            o::ID_CONNECTION_BANNED => DisconnectReason::Banned,
            o::ID_IP_RECENTLY_CONNECTED => DisconnectReason::RecentlyConnected,
            o::ID_OPEN_CONNECTION_REPLY_1 if matches!(self.state, State::Open1 { .. }) => {
                let reply = o::parse_reply_1(data, order)?;
                self.mtu = self.mtu.min(reply.mtu);
                self.server_guid = Some(reply.server_guid);
                self.state = State::Open2 {
                    cookie: reply.cookie,
                    attempts: 0,
                    next: now,
                };
                self.handle_timeout(now);
                return Ok(());
            }
            o::ID_OPEN_CONNECTION_REPLY_2 if matches!(self.state, State::Open2 { .. }) => {
                let reply = o::parse_reply_2(data, order)?;
                self.mtu = self.mtu.min(reply.mtu);
                let profile = self.cfg.profile;
                let cfg = ConnConfig {
                    format: profile.format,
                    mtu: self.mtu,
                    idle_timeout: self.cfg.idle_timeout,
                    ping_interval: self.cfg.ping_interval,
                    recv_limits: profile.client_recv_limits,
                    congestion_window: profile.client_congestion_window,
                };
                let mut conn = Conn::new(self.epoch, cfg, now);
                let request = c::connection_request(order, self.cfg.guid, conn.time(now));
                conn.queue(request, Reliability::Reliable, 0, Priority::Immediate);
                self.state = State::Handshaking(conn);
                return Ok(());
            }
            _ => return Ok(()),
        };
        self.fail(reason);
        Ok(())
    }

    pub(super) fn handle_messages(&mut self, now: Instant) -> Result<(), DisconnectReason> {
        let (addresses, order) = (
            self.cfg.profile.internal_addresses,
            self.cfg.profile.format.byte_order,
        );
        while let Some(msg) = self.conn_mut().and_then(|conn| conn.pop_message(now)) {
            match msg[0] {
                c::ID_CONNECTION_REQUEST_ACCEPTED => {
                    let State::Handshaking(conn) = &mut self.state else {
                        continue;
                    };
                    let server_time = c::parse_request_accepted(&msg, order)
                        .map_err(|e| DisconnectReason::Protocol(e.to_string()))?;
                    let nic = c::new_incoming_connection(
                        order,
                        self.server,
                        server_time,
                        conn.time(now),
                        addresses,
                    );
                    conn.queue(nic, Reliability::ReliableOrdered, 0, Priority::Immediate);
                    if let State::Handshaking(conn) =
                        std::mem::replace(&mut self.state, State::Closed)
                    {
                        self.state = State::Connected(conn);
                        self.events.push_back(Event::Connected { mtu: self.mtu });
                    }
                }
                c::ID_DISCONNECTION_NOTIFICATION => {
                    self.fail(DisconnectReason::ServerClosed);
                    return Ok(());
                }
                _ if self.is_connected() => self.events.push_back(Event::Message(msg)),
                _ => {}
            }
        }
        Ok(())
    }
}

pub(super) fn mtu_at(cfg: &Config, idx: usize) -> u16 {
    cfg.profile
        .mtu_sizes
        .get(idx)
        .copied()
        .unwrap_or(o::MIN_MTU)
}
