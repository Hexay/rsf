//! WebRCON on a real server (both threads) over loopback: a websocket client runs commands and
//! gets replies tagged with its Identifier; a wrong password is refused; no password or a weak
//! one leaves RCON off.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use rsf_server::conn::auth::DevAuth;
use rsf_server::testing::{write_synthetic_map, write_synthetic_truth};
use rsf_server::{RunningServer, ServerConfig};
use serde_json::Value;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{WebSocketStream, client_async};

const PASSWORD: &str = "rcon-test-password";

fn server(tag: &str, password: &str) -> RunningServer {
    let dir = std::env::temp_dir().join(format!("rsf-rcon-{tag}-{}", std::process::id()));
    let mut cfg = ServerConfig::new(write_synthetic_map(&dir, 1000, 31337).unwrap());
    cfg.truth = write_synthetic_truth(&dir.join("truth")).unwrap();
    cfg.colliders = None;
    cfg.bind = "127.0.0.1:0".parse().unwrap();
    cfg.rcon.ip = "127.0.0.1".into();
    cfg.rcon.password = password.into();
    RunningServer::spawn(cfg, Box::new(DevAuth::default())).unwrap()
}

fn block_on<F: std::future::Future>(f: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(f)
}

async fn connect(addr: std::net::SocketAddr, path: &str) -> Option<WebSocketStream<TcpStream>> {
    let tcp = TcpStream::connect(addr).await.unwrap();
    client_async(format!("ws://{addr}/{path}"), tcp).await.ok().map(|(ws, _)| ws)
}

/// The next message satisfying `pick`, skipping console output streamed meanwhile.
async fn next_where(ws: &mut WebSocketStream<TcpStream>, pick: impl Fn(&Value) -> bool) -> Value {
    loop {
        let msg = tokio::time::timeout(Duration::from_secs(10), ws.next())
            .await
            .expect("timed out")
            .expect("closed")
            .unwrap();
        if let Message::Text(t) = msg {
            let v: Value = serde_json::from_str(t.as_str()).unwrap();
            if pick(&v) {
                return v;
            }
        }
    }
}

#[test]
fn commands_reply_with_their_identifier() {
    let server = server("ok", PASSWORD);
    let addr = server.rcon_addr().expect("RCON listening");
    block_on(async {
        let mut ws = connect(addr, PASSWORD).await.expect("handshake");
        let send = |id: i32, line: &str| {
            Message::text(serde_json::json!({"Identifier": id, "Message": line, "Name": "WebRcon"}).to_string())
        };
        ws.send(send(5, "no.such.command")).await.unwrap();
        ws.send(send(7, "banlistex")).await.unwrap();
        let r = next_where(&mut ws, |v| v["Identifier"] != 0).await;
        assert_eq!(r["Identifier"], 7, "an unknown command gets no reply: {r}");
        assert_eq!((r["Message"].as_str(), r["Type"].as_str()), (Some(""), Some("Generic")));

        ws.send(send(8, "say hello rcon")).await.unwrap();
        let chat = next_where(&mut ws, |v| v["Type"] == "Chat").await;
        assert_eq!(chat["Identifier"], -1);
        let entry: Value = serde_json::from_str(chat["Message"].as_str().unwrap()).unwrap();
        assert_eq!((entry["Message"].as_str(), entry["Channel"].as_i64()), (Some("hello rcon"), Some(2)));
        assert_eq!(next_where(&mut ws, |v| v["Identifier"] == 8).await["Message"], "");

        ws.send(send(9, "rcon.ban_ip 10.0.0.0/8")).await.unwrap();
        assert_eq!(next_where(&mut ws, |v| v["Identifier"] == 9).await["Message"], "Banned 10.0.0.0/8");
    });
    server.shutdown().unwrap();
}

#[test]
fn wrong_password_is_refused() {
    let server = server("refuse", PASSWORD);
    let addr = server.rcon_addr().expect("RCON listening");
    block_on(async {
        assert!(connect(addr, "not-the-password").await.is_none());
        assert!(connect(addr, "").await.is_none());
        assert!(connect(addr, PASSWORD).await.is_some(), "under the failure limit");
    });
    server.shutdown().unwrap();
}

#[test]
fn no_or_weak_password_leaves_rcon_off() {
    for (tag, password) in [("empty", ""), ("weak", "changeme")] {
        let server = server(tag, password);
        assert_eq!(server.rcon_addr(), None, "{tag}");
        server.shutdown().unwrap();
    }
}
