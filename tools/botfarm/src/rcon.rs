//! Vanilla's web RCON (`+rcon.web 1`): commands over one connection, each answered by its
//! Identifier. Gotcha: vanilla resets connections opened in a quick burst (dozens in a second),
//! so a batch goes through [`commands`], not a loop over [`command`].

use std::net::TcpStream;
use std::time::{Duration, Instant};

use tungstenite::Message;

const TIMEOUT: Duration = Duration::from_secs(30);

/// Runs `line` on the server's console and returns its reply.
pub fn command(port: u16, password: &str, line: &str) -> Result<String, String> {
    commands(port, password, &[line.to_owned()]).map(|mut r| r.pop().unwrap_or_default())
}

/// Runs each line in order on one connection; the replies, in the same order.
pub fn commands(port: u16, password: &str, lines: &[String]) -> Result<Vec<String>, String> {
    run(port, password, lines, |_| true, TIMEOUT)
}

/// [`command`] for a command that logs while it runs: vanilla sends those log lines under the
/// command's Identifier ahead of its return value, so the replies are read (joined by newlines)
/// until one satisfies `done`, for up to `timeout`.
pub fn command_until(port: u16, password: &str, line: &str, done: impl Fn(&str) -> bool, timeout: Duration) -> Result<String, String> {
    run(port, password, &[line.to_owned()], done, timeout).map(|mut r| r.pop().unwrap_or_default())
}

fn run(port: u16, password: &str, lines: &[String], done: impl Fn(&str) -> bool, timeout: Duration) -> Result<Vec<String>, String> {
    let first = lines.first().map_or("", String::as_str);
    let err = |e: &dyn std::fmt::Display| format!("rcon 127.0.0.1:{port} '{first}': {e}");
    let mut ws = connect(port, password).map_err(|e| err(&e))?;
    let mut replies = Vec::with_capacity(lines.len());
    for (i, line) in lines.iter().enumerate() {
        let id = 1001 + i as i64;
        let req = serde_json::json!({ "Identifier": id, "Message": line, "Name": "WebRcon" });
        ws.send(Message::text(req.to_string())).map_err(|e| err(&e))?;
        replies.push(reply(&mut ws, id, &done, timeout).map_err(|e| format!("rcon 127.0.0.1:{port} '{line}': {e}"))?);
    }
    // Send a Close frame but don't await vanilla's reply (its handshake can hang); a socket dropped
    // without one makes web RCON reset every later connection.
    _ = ws.close(None);
    _ = ws.flush();
    Ok(replies)
}

/// Connect + handshake, retried: a connection right after the last one's close is sometimes
/// reset (seg-2: the next window's save batch, ~1 s after the end save's). Nothing ran yet, so a
/// retry is safe.
fn connect(port: u16, password: &str) -> Result<tungstenite::WebSocket<TcpStream>, String> {
    let once = || -> Result<_, String> {
        let stream = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
        stream.set_read_timeout(Some(Duration::from_secs(1))).map_err(|e| e.to_string())?;
        tungstenite::client(format!("ws://127.0.0.1:{port}/{password}"), stream).map(|(ws, _)| ws).map_err(|e| e.to_string())
    };
    let mut last = String::new();
    for _ in 0..CONNECT_TRIES {
        match once() {
            Ok(ws) => return Ok(ws),
            Err(e) => last = e,
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    Err(format!("{last} ({CONNECT_TRIES} tries)"))
}

const CONNECT_TRIES: u32 = 5;

fn reply(ws: &mut tungstenite::WebSocket<TcpStream>, id: i64, done: impl Fn(&str) -> bool, timeout: Duration) -> Result<String, String> {
    let end = Instant::now() + timeout;
    let mut got: Vec<String> = Vec::new();
    // Broadcast log lines (Identifier 0/-1) arrive interleaved with the reply.
    while Instant::now() < end {
        match ws.read() {
            Ok(Message::Text(t)) => {
                let v: serde_json::Value = serde_json::from_str(&t).map_err(|e| e.to_string())?;
                if v["Identifier"] == id {
                    let msg = v["Message"].as_str().unwrap_or_default().to_owned();
                    let last = done(&msg);
                    got.push(msg);
                    if last {
                        return Ok(got.join("\n"));
                    }
                }
            }
            Ok(_) => {}
            Err(tungstenite::Error::Io(e))
                if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    match got.is_empty() {
        true => Err(format!("no reply within {} s", timeout.as_secs())),
        false => Err(format!("no final reply within {} s; got: {}", timeout.as_secs(), got.join(" | "))),
    }
}
