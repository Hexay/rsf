#[cfg(test)]
mod tests;

use std::time::{Duration, Instant};

use bytes::Bytes;

use crate::reliability::{RecvLimits, RecvState, SendQueue};
use crate::types::{DisconnectReason, Priority};
use crate::wire::datagram::{
    FLAG_ACK, FLAG_NACK, Frame, Reliability, decode_acks, read_datagram_header,
};
use crate::wire::{Format, Reader, connected as c, offline as o};

/// ACKs and NACKs leave on this tick, like RakNet's update loop, not per datagram: vanilla covers
/// ~4.6 datagrams per ACK after a 5 ms median wait (2026-10-03 capture; acacia-capdiff `pacing`).
const ACK_TICK: Duration = Duration::from_millis(10);

pub(crate) struct ConnConfig {
    pub format: Format,
    pub mtu: u16,
    pub idle_timeout: Duration,
    pub ping_interval: Duration,
    pub recv_limits: RecvLimits,
    /// Send under a congestion window; see [`crate::Profile::client_congestion_window`].
    pub congestion_window: bool,
}

/// The connected half of a RakNet connection, shared by client and server: reliability, ACKs,
/// answering pings, sending our own and the idle timeout.
pub(crate) struct Conn {
    epoch: Instant,
    format: Format,
    mtu: u16,
    idle_timeout: Duration,
    ping_interval: Duration,
    send: SendQueue,
    recv: RecvState,
    last_recv: Instant,
    last_ping: Instant,
    /// The tick that flushes pending ACKs and NACKs.
    ack_at: Option<Instant>,
}

impl Conn {
    pub fn new(epoch: Instant, cfg: ConnConfig, now: Instant) -> Self {
        Self {
            epoch,
            format: cfg.format,
            // The peer names the MTU; below the floor the payload arithmetic would underflow.
            mtu: cfg.mtu.max(o::MIN_MTU),
            idle_timeout: cfg.idle_timeout,
            ping_interval: cfg.ping_interval,
            send: SendQueue::new(cfg.congestion_window, cfg.format, epoch),
            recv: RecvState::new(cfg.recv_limits, cfg.format),
            last_recv: now,
            last_ping: now,
            ack_at: None,
        }
    }

    /// The first [`ACK_TICK`] boundary after `now`, counted from the connection's epoch.
    fn next_ack_tick(&self, now: Instant) -> Instant {
        let ticks = now.saturating_duration_since(self.epoch).as_nanos() / ACK_TICK.as_nanos() + 1;
        self.epoch + ACK_TICK * ticks as u32
    }

    pub fn mtu(&self) -> u16 {
        self.mtu
    }

    pub fn rtt(&self) -> Option<Duration> {
        self.send.rtt()
    }

    pub fn send_queue(&self) -> &SendQueue {
        &self.send
    }

    pub fn time(&self, now: Instant) -> i64 {
        now.saturating_duration_since(self.epoch).as_millis() as i64
    }

    fn max_payload(&self) -> usize {
        usize::from(self.mtu - o::UDP_OVERHEAD)
    }

    /// `channel` must be below `CHANNELS`; callers check.
    pub fn queue(
        &mut self,
        data: Bytes,
        reliability: Reliability,
        channel: u8,
        priority: Priority,
    ) {
        let max = self.max_payload();
        self.send.push(data, reliability, channel, priority, max);
    }

    /// Handles a datagram with the valid flag; reassembled messages wait in [`Conn::pop_message`].
    pub fn handle_datagram(&mut self, now: Instant, data: &Bytes) -> Result<(), DisconnectReason> {
        self.last_recv = now;
        let protocol = |e: &dyn std::fmt::Display| DisconnectReason::Protocol(e.to_string());
        let (flags, f) = (data[0], self.format);
        if flags & FLAG_ACK != 0 {
            return decode_acks(data, f, |a, b| self.send.on_ack(now, a, b))
                .map_err(|e| protocol(&e));
        }
        if flags & FLAG_NACK != 0 {
            return decode_acks(data, f, |a, b| self.send.on_nack(a, b)).map_err(|e| protocol(&e));
        }
        let mut r = Reader::new(data, f.byte_order);
        let (time, seq) = read_datagram_header(&mut r, f).map_err(|e| protocol(&e))?;
        self.recv.on_datagram(seq, time);
        if self.ack_at.is_none() {
            self.ack_at = Some(self.next_ack_tick(now));
        }
        while r.remaining() > 0 {
            let frame = Frame::decode(&mut r, data).map_err(|e| protocol(&e))?;
            self.recv
                .on_frame(frame, data.len())
                .map_err(|e| protocol(&e))?;
        }
        Ok(())
    }

    /// The next reassembled message, after answering connected pings and dropping pongs.
    pub fn pop_message(&mut self, now: Instant) -> Option<Bytes> {
        let o = self.format.byte_order;
        while let Some(msg) = self.recv.ready.pop_front() {
            match msg.first() {
                Some(&c::ID_CONNECTED_PING) => {
                    if let Ok(time) = c::parse_timestamp(&msg, o) {
                        self.send
                            .push_control(c::connected_pong(o, time, self.time(now)));
                    }
                }
                Some(&c::ID_CONNECTED_PONG) | None => {}
                Some(_) => return Some(msg),
            }
        }
        None
    }

    pub fn poll_transmit(&mut self, now: Instant) -> Option<Bytes> {
        let max = self.max_payload();
        if self.ack_at.is_some_and(|t| t <= now) {
            if let Some(ack) = self.recv.poll_ack(max) {
                return Some(ack);
            }
            self.ack_at = None;
        }
        self.send.pack(now, max)
    }

    pub fn poll_timeout(&self) -> Instant {
        let idle = self.last_recv + self.idle_timeout;
        let ping = self.last_ping + self.ping_interval;
        let ack = self.ack_at.unwrap_or(idle);
        idle.min(ping)
            .min(ack)
            .min(self.send.next_resend().unwrap_or(idle))
    }

    pub fn handle_timeout(&mut self, now: Instant) -> Result<(), DisconnectReason> {
        if now >= self.last_recv + self.idle_timeout {
            return Err(DisconnectReason::Timeout);
        }
        self.send.on_timeout(now);
        if now >= self.last_ping + self.ping_interval {
            self.last_ping = now;
            self.send
                .push_control(c::connected_ping(self.format.byte_order, self.time(now)));
        }
        Ok(())
    }

    /// Queues a disconnection notification and packs everything still queued into datagrams.
    pub fn close(&mut self, now: Instant) -> Vec<Bytes> {
        let bye = c::disconnection_notification();
        self.queue(bye, Reliability::ReliableOrdered, 0, Priority::Normal);
        self.send.flush(now, self.max_payload())
    }
}
