//! Our side's loopback socket, with loss, reordering and a blackhole in either direction, and a
//! tap of every datagram that arrives (before faults) for wire-shape checks.

use std::net::{SocketAddr, UdpSocket};

use bytes::Bytes;

/// Keeps the tap bounded on multi-megabyte transfers.
const TAP_LIMIT: usize = 20_000;

#[derive(Default)]
pub struct Faults {
    /// Drop every nth datagram.
    pub drop_every: Option<u64>,
    /// Hand over each burst back to front.
    pub reverse_bursts: bool,
    pub blackhole: bool,
    pub drop_if: Option<fn(&[u8]) -> bool>,
    seen: u64,
    pub dropped: u64,
}

impl Faults {
    fn passes(&mut self, d: &[u8]) -> bool {
        self.seen += 1;
        let drop = self.blackhole
            || self.drop_if.is_some_and(|f| f(d))
            || self.drop_every.is_some_and(|n| self.seen.is_multiple_of(n));
        self.dropped += u64::from(drop);
        !drop
    }

    fn order<T>(&self, mut burst: Vec<T>) -> Vec<T> {
        if self.reverse_bursts {
            burst.reverse();
        }
        burst
    }
}

pub struct Link {
    sock: UdpSocket,
    pub inbound: Faults,
    pub outbound: Faults,
    held: Vec<(SocketAddr, Bytes)>,
    pub tap_in: Vec<(SocketAddr, Bytes)>,
    pub tap_out: Vec<Bytes>,
}

impl Link {
    pub fn bind() -> Self {
        let sock = UdpSocket::bind("127.0.0.1:0").expect("bind loopback");
        sock.set_nonblocking(true).expect("non-blocking socket");
        Self {
            sock,
            inbound: Faults::default(),
            outbound: Faults::default(),
            held: Vec::new(),
            tap_in: Vec::new(),
            tap_out: Vec::new(),
        }
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.sock.local_addr().expect("bound socket")
    }

    /// Every datagram waiting on the socket that survives the inbound faults.
    pub fn recv(&mut self) -> Vec<(SocketAddr, Bytes)> {
        let mut buf = [0u8; 2048];
        let mut burst = Vec::new();
        loop {
            match self.sock.recv_from(&mut buf) {
                Ok((n, from)) => {
                    let d = Bytes::copy_from_slice(&buf[..n]);
                    if self.tap_in.len() < TAP_LIMIT {
                        self.tap_in.push((from, d.clone()));
                    }
                    if self.inbound.passes(&d) {
                        burst.push((from, d));
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                // Windows: an ICMP port-unreachable for an earlier send.
                Err(e) if e.kind() == std::io::ErrorKind::ConnectionReset => {}
                Err(e) => panic!("recv: {e}"),
            }
        }
        self.inbound.order(burst)
    }

    /// Queues `d` for [`Link::flush`] unless the outbound faults drop it.
    pub fn send(&mut self, to: SocketAddr, d: Bytes) {
        if self.tap_out.len() < TAP_LIMIT {
            self.tap_out.push(d.clone());
        }
        if self.outbound.passes(&d) {
            self.held.push((to, d));
        }
    }

    /// The first datagrams each way as `id:len`, for a failure message.
    pub fn trace(&self) -> String {
        let fmt = |d: &Bytes| {
            let head: String = d.iter().take(40).map(|b| format!("{b:02x}")).collect();
            if d.len() > 64 {
                format!("{:02x}:{}", d[0], d.len())
            } else {
                format!("{}:{head}", d.len())
            }
        };
        let inbound: Vec<String> = self
            .tap_in
            .iter()
            .take(40)
            .map(|(from, d)| format!("{}>{}", from.port(), fmt(d)))
            .collect();
        let outbound: Vec<String> = self.tap_out.iter().take(40).map(fmt).collect();
        format!("in [{}]\nout [{}]", inbound.join(" "), outbound.join(" "))
    }

    pub fn flush(&mut self) {
        let burst = std::mem::take(&mut self.held);
        for (to, d) in self.outbound.order(burst) {
            // A full socket buffer is loss, which RakNet handles.
            _ = self.sock.send_to(&d, to);
        }
    }
}
