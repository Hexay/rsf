//! The websocket side, on the net thread's tokio runtime: accept with Fleck's connection limits,
//! check the password in the request path (`Listener.OnConnection`), then pump JSON commands to
//! the sim and the client's queue to the socket.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::Role;

use super::hub::Hub;
use super::wire::Command;

/// Fleck's `WebSocketConnection` buffer: a request head past this is not a websocket request.
const MAX_HEAD: usize = 16 * 1024;
/// Ours, not Fleck's: a connection that never finishes its request stops holding a slot.
const HEAD_TIMEOUT: Duration = Duration::from_secs(30);
/// What Fleck's `Close()` writes before its handshake goes out: a close frame, code 1000.
const CLOSE_FRAME: [u8; 4] = [0x88, 0x02, 0x03, 0xE8];

pub type Deliver = Arc<dyn Fn(Command) -> bool + Send + Sync>;

pub struct Listener {
    pub hub: Arc<Hub>,
    pub password: String,
    /// `rcon.maxconnections` / `rcon.maxconnectionsperip`; -1 = no limit.
    pub max_connections: i32,
    pub max_per_ip: i32,
    pub deliver: Deliver,
}

/// Fleck's `ConnectionLimiter`: total and per-IP open sockets, and at most 5 accepts per IP in a
/// 5 s window.
#[derive(Default)]
struct Limiter {
    total: i32,
    per_ip: HashMap<IpAddr, (i32, u32, Instant)>,
}

impl Limiter {
    /// port: Fleck.ConnectionLimiter.TryAdd
    #[crate::probe::hit]
    fn try_add(&mut self, ip: IpAddr, max: i32, max_per_ip: i32, now: Instant) -> bool {
        if max != -1 && self.total >= max {
            return false;
        }
        let (active, attempts, window) = self.per_ip.entry(ip).or_insert((0, 0, now));
        if now.duration_since(*window) > Duration::from_secs(5) {
            (*window, *attempts) = (now, 0);
        } else {
            *attempts += 1;
        }
        if *attempts >= 5 || (max_per_ip != -1 && *active >= max_per_ip) {
            return false;
        }
        *active += 1;
        self.total += 1;
        true
    }

    /// port: Fleck.ConnectionLimiter.Remove
    #[crate::probe::hit]
    fn remove(&mut self, ip: IpAddr) {
        if let Some((active, attempts, _)) = self.per_ip.get_mut(&ip) {
            if *active > 0 {
                *active -= 1;
                self.total -= 1;
            }
            if *active == 0 && *attempts == 0 {
                self.per_ip.remove(&ip);
            }
        }
    }
}

/// Holds a limiter slot for one socket's lifetime.
struct Slot(Arc<Mutex<Limiter>>, IpAddr);

impl Drop for Slot {
    fn drop(&mut self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).remove(self.1);
    }
}

impl Listener {
    /// Accepts until the runtime stops.
    pub async fn serve(self, socket: std::net::TcpListener) {
        let listener = match TcpListener::from_std(socket) {
            Ok(l) => l,
            Err(e) => return tracing::warn!("Couldn't start RCON Listener: {e}"),
        };
        let this = Arc::new(self);
        let limiter = Arc::new(Mutex::new(Limiter::default()));
        loop {
            let (stream, from) = match listener.accept().await {
                Ok(v) => v,
                Err(e) => {
                    tracing::debug!("rcon accept: {e}");
                    continue;
                }
            };
            let ip = from.ip().to_canonical();
            let admitted = limiter.lock().unwrap_or_else(|e| e.into_inner()).try_add(
                ip,
                this.max_connections,
                this.max_per_ip,
                Instant::now(),
            );
            if !admitted {
                continue;
            }
            let slot = Slot(limiter.clone(), ip);
            let this = this.clone();
            tokio::spawn(async move {
                this.connection(stream, from).await;
                drop(slot);
            });
        }
    }

    /// port: Listener.OnConnection — banned or wrong password: Fleck's close frame, no handshake.
    #[crate::probe::hit]
    async fn connection(&self, mut stream: TcpStream, from: SocketAddr) {
        _ = stream.set_nodelay(true);
        let ip = from.ip().to_canonical();
        let Ok(Some((path, key, rest))) = tokio::time::timeout(HEAD_TIMEOUT, read_head(&mut stream)).await
        else {
            return;
        };
        let expected = format!("/{}", self.password);
        if self.hub.bans().is_banned(ip, Instant::now()) {
            tracing::info!("RCON: Banned IP {ip} attempted to connect.");
            if path == expected {
                tracing::info!("RCON: CRITICAL - Banned IP {ip} supplied the correct password. Access was still denied.");
            }
            _ = stream.write_all(&CLOSE_FRAME).await;
            return;
        }
        if path != expected {
            tracing::info!("RCON: IP {ip} attempted to connect with incorrect password.");
            _ = stream.write_all(&CLOSE_FRAME).await;
            if self.hub.bans().record_failure(ip, Instant::now()) {
                tracing::info!(
                    "RCON: IP {ip} banned for {} seconds due to reaching max password failure attempts ({})",
                    super::bans::BAN_DURATION.as_secs(),
                    super::bans::MAX_PASSWORD_FAILURES
                );
            }
            return;
        }
        let accept = derive_accept_key(key.as_bytes());
        let head = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
        );
        if stream.write_all(head.as_bytes()).await.is_err() {
            return;
        }
        let ws = WebSocketStream::from_partially_read(stream, rest, Role::Server, None).await;
        let (id, out) = self.hub.add(ip);
        self.pump(ws, id, ip, out).await;
        self.hub.remove(id);
    }

    /// Client → sim (`socket.OnMessage`) and queue → client until either side ends.
    async fn pump(
        &self,
        ws: WebSocketStream<TcpStream>,
        id: i32,
        ip: IpAddr,
        mut out: tokio::sync::mpsc::Receiver<Arc<str>>,
    ) {
        let (mut sink, mut source) = ws.split();
        loop {
            tokio::select! {
                next = out.recv() => match next {
                    Some(json) => if sink.send(Message::text(&*json)).await.is_err() { return },
                    None => {
                        _ = sink.send(Message::Close(None)).await;
                        return;
                    }
                },
                msg = source.next() => match msg {
                    Some(Ok(Message::Text(t))) => match Command::parse(t.as_str(), id, ip) {
                        Some(cmd) => if !(self.deliver)(cmd) { return },
                        None => tracing::debug!("rcon {ip}: not a command: {}", t.as_str()),
                    },
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return,
                    Some(Ok(_)) => {}
                },
            }
        }
    }
}

/// The request head: its raw path (Fleck compares it unescaped), `Sec-WebSocket-Key`, and any
/// bytes read past the head. `None` for a request that is not a websocket upgrade.
async fn read_head(stream: &mut TcpStream) -> Option<(String, String, Vec<u8>)> {
    let mut buf = Vec::with_capacity(1024);
    let end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() >= MAX_HEAD {
            return None;
        }
        let mut chunk = [0u8; 1024];
        let n = stream.read(&mut chunk).await.ok().filter(|n| *n > 0)?;
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = std::str::from_utf8(&buf[..end]).ok()?;
    let mut lines = head.split("\r\n");
    let mut request = lines.next()?.split(' ');
    let (method, path) = (request.next()?, request.next()?);
    if method != "GET" {
        return None;
    }
    let key = lines
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("sec-websocket-key"))
        .map(|(_, v)| v.trim().to_owned())?;
    Some((path.to_owned(), key, buf[end..].to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limiter_caps_per_ip_and_bursts() {
        let mut l = Limiter::default();
        let (a, b): (IpAddr, IpAddr) = ("1.1.1.1".parse().unwrap(), "2.2.2.2".parse().unwrap());
        let t = Instant::now();
        assert!((0..2).all(|_| l.try_add(a, 500, 2, t)));
        assert!(!l.try_add(a, 500, 2, t), "per-IP cap");
        l.remove(a);
        assert!(l.try_add(a, 500, 2, t));
        assert!(!l.try_add(a, 500, 9, t), "fifth attempt inside the 5 s window");
        assert!(l.try_add(a, 500, 9, t + Duration::from_secs(6)));
        assert!(!l.try_add(b, 3, -1, t), "total cap");
    }
}
