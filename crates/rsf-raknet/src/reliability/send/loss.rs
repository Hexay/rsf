//! The send queue's reaction to ACKs, NACKs and resend timeouts.

use std::collections::BTreeMap;
use std::time::Instant;

use super::{InFlight, SendQueue};
use crate::wire::{U24_MASK, unwrap24};

impl SendQueue {
    /// Puts a lost datagram's frames back at the head of the normal queue.
    fn requeue(&mut self, lost: InFlight) {
        self.resent += 1;
        for f in lost.frames.into_iter().rev() {
            self.queued_bytes += f.body.len();
            self.pending.push_front(f);
        }
    }

    fn resolve_range(&self, start: u32, end: u32) -> (u64, u64) {
        let start = unwrap24(self.next_datagram.saturating_sub(1), start);
        (
            start,
            start + u64::from(end.wrapping_sub(start as u32) & U24_MASK),
        )
    }

    pub fn on_ack(&mut self, now: Instant, start: u32, end: u32) {
        let (start, end) = self.resolve_range(start, end);
        let first = |m: &BTreeMap<u64, InFlight>| m.range(start..=end).next().map(|(&k, _)| k);
        while let Some(acked) = first(&self.in_flight).and_then(|k| self.in_flight.remove(&k)) {
            let rtt = now.saturating_duration_since(acked.sent_at);
            self.congestion.on_ack(rtt, self.window_limited);
        }
    }

    pub fn on_nack(&mut self, start: u32, end: u32) {
        let (start, end) = self.resolve_range(start, end);
        // Newest first, so the oldest datagram's frames end up at the head of the queue.
        let last = |m: &BTreeMap<u64, InFlight>| m.range(start..=end).next_back().map(|(&k, _)| k);
        while let Some((seq, lost)) =
            last(&self.in_flight).and_then(|k| self.in_flight.remove_entry(&k))
        {
            self.congestion.on_nack(seq, self.next_datagram);
            self.requeue(lost);
        }
    }

    pub fn on_timeout(&mut self, now: Instant) {
        let rto = self.congestion.rto();
        let mut expired = Vec::new();
        while let Some(entry) = self.in_flight.first_entry() {
            if entry.get().sent_at + rto > now {
                break;
            }
            self.congestion
                .on_resend_timeout(*entry.key(), self.next_datagram);
            expired.push(entry.remove());
        }
        for lost in expired.into_iter().rev() {
            self.requeue(lost);
        }
    }

    pub fn next_resend(&self) -> Option<Instant> {
        self.in_flight
            .first_key_value()
            .map(|(_, f)| f.sent_at + self.congestion.rto())
    }
}
