//! The state the websocket side and the sim share (`Facepunch.Rcon.Listener`'s client table and
//! bans): every authorised client's outbound queue, sends by id or to all, the IP bans.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use tokio::sync::mpsc;

use super::bans::{Bans, IpNetwork};

/// Fleck's per-connection pending-send cap: a client this far behind is disconnected.
pub const MAX_PENDING: usize = 2048;

struct Client {
    ip: IpAddr,
    out: mpsc::Sender<Arc<str>>,
}

#[derive(Default)]
pub struct Hub {
    next_id: AtomicI32,
    clients: Mutex<HashMap<i32, Client>>,
    bans: Mutex<Bans>,
}

/// A poisoned lock only means a panic elsewhere mid-update; the maps stay usable.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Hub {
    pub fn new(bans: Bans) -> Arc<Self> {
        Arc::new(Self {
            bans: Mutex::new(bans),
            ..Self::default()
        })
    }

    /// `socket.OnOpen`: a fresh connection id and the queue its writer drains.
    pub fn add(&self, ip: IpAddr) -> (i32, mpsc::Receiver<Arc<str>>) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed) + 1;
        let (out, rx) = mpsc::channel(MAX_PENDING);
        lock(&self.clients).insert(id, Client { ip, out });
        (id, rx)
    }

    /// `socket.OnClose`. Dropping the queue's sender also ends that client's writer.
    pub fn remove(&self, id: i32) {
        lock(&self.clients).remove(&id);
    }

    pub fn client_count(&self) -> usize {
        lock(&self.clients).len()
    }

    /// port: Listener.SendMessage — a full or closed queue drops the client.
    #[crate::probe::hit]
    pub fn send(&self, id: i32, json: Arc<str>) {
        let mut clients = lock(&self.clients);
        if clients.get(&id).is_some_and(|c| c.out.try_send(json).is_err()) {
            clients.remove(&id);
        }
    }

    /// port: Listener.BroadcastMessage
    #[crate::probe::hit]
    pub fn broadcast(&self, json: Arc<str>) {
        lock(&self.clients).retain(|_, c| c.out.try_send(json.clone()).is_ok());
    }

    pub fn bans(&self) -> MutexGuard<'_, Bans> {
        lock(&self.bans)
    }

    /// port: Listener.BanIP — saves the ban and kicks every connected client inside it.
    #[crate::probe::hit]
    pub fn ban(&self, net: IpNetwork) {
        self.bans().ban(net);
        let kicked: Vec<IpAddr> = {
            let mut clients = lock(&self.clients);
            let ips = clients.values().filter(|c| net.contains(c.ip)).map(|c| c.ip).collect();
            clients.retain(|_, c| !net.contains(c.ip));
            ips
        };
        for ip in kicked {
            tracing::info!("RCON: Banned IP {ip} connected and was kicked.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_that_stops_reading_is_dropped_at_the_cap() {
        let hub = Hub::new(Bans::default());
        let (id, _rx) = hub.add("127.0.0.1".parse().unwrap());
        let msg: Arc<str> = Arc::from("x");
        for _ in 0..MAX_PENDING {
            hub.send(id, msg.clone());
        }
        assert_eq!(hub.client_count(), 1);
        hub.broadcast(msg);
        assert_eq!(hub.client_count(), 0);
    }

    #[test]
    fn ban_kicks_matching_clients() {
        let hub = Hub::new(Bans::default());
        let (_a, _ra) = hub.add("10.0.0.5".parse().unwrap());
        let (_b, _rb) = hub.add("11.0.0.5".parse().unwrap());
        hub.ban(IpNetwork::parse("10.0.0.0/8").unwrap());
        assert_eq!(hub.client_count(), 1);
    }
}
