//! Vanilla's web RCON (`+rcon.web 1`): one command per connection, answered by its Identifier.

use std::net::TcpStream;
use std::time::{Duration, Instant};

use tungstenite::Message;

const TIMEOUT: Duration = Duration::from_secs(30);

/// Runs `line` on the server's console and returns its reply.
pub fn command(port: u16, password: &str, line: &str) -> Result<String, String> {
    let err = |e: &dyn std::fmt::Display| format!("rcon 127.0.0.1:{port} '{line}': {e}");
    let stream = TcpStream::connect(("127.0.0.1", port)).map_err(|e| err(&e))?;
    stream.set_read_timeout(Some(Duration::from_secs(1))).map_err(|e| err(&e))?;
    let (mut ws, _) =
        tungstenite::client(format!("ws://127.0.0.1:{port}/{password}"), stream).map_err(|e| err(&e))?;
    let id = 1001;
    let req = serde_json::json!({ "Identifier": id, "Message": line, "Name": "WebRcon" });
    ws.send(Message::text(req.to_string())).map_err(|e| err(&e))?;
    let end = Instant::now() + TIMEOUT;
    // Broadcast log lines (Identifier 0/-1) arrive interleaved with the reply.
    while Instant::now() < end {
        match ws.read() {
            Ok(Message::Text(t)) => {
                let v: serde_json::Value = serde_json::from_str(&t).map_err(|e| err(&e))?;
                if v["Identifier"] == id {
                    // Vanilla's close handshake can hang: drop the socket instead.
                    return Ok(v["Message"].as_str().unwrap_or_default().to_owned());
                }
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(e) => return Err(err(&e)),
        }
    }
    Err(err(&"no reply within 30 s"))
}
