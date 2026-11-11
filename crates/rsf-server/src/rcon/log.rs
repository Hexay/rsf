//! Console output to RCON (`RCon.OnMessage` on `Output.OnMessage`): a tracing layer plus
//! [`console_line`] for the server console's printed replies. While an RCON command runs on this
//! thread its output goes only to that client, with the command's Identifier; otherwise every
//! client of every running listener gets it with Identifier 0.

use std::cell::RefCell;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, Weak};

use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::Context;

use super::hub::Hub;
use super::{LogType, Response};

static HUBS: Mutex<Vec<Weak<Hub>>> = Mutex::new(Vec::new());

/// The command running on this thread: its client's hub, connection and Identifier.
struct Running {
    hub: Arc<Hub>,
    conn: i32,
    identifier: i32,
}

thread_local! {
    static RUNNING: RefCell<Option<Running>> = const { RefCell::new(None) };
    /// `RCon.isInput`: output that must not reach RCON (the `rcon.print` echo).
    static QUIET: RefCell<bool> = const { RefCell::new(false) };
}

/// A listener's hub starts receiving console output.
pub fn register(hub: &Arc<Hub>) {
    let mut hubs = HUBS.lock().unwrap_or_else(|e| e.into_inner());
    hubs.retain(|h| h.strong_count() > 0);
    hubs.push(Arc::downgrade(hub));
}

/// Runs `f` with this thread's output routed to one client as replies to `identifier`
/// (`RCon.responseConnection` / `responseIdentifier`).
pub fn replying_to<R>(hub: &Arc<Hub>, conn: i32, identifier: i32, f: impl FnOnce() -> R) -> R {
    let prev = RUNNING.with(|r| {
        r.borrow_mut().replace(Running {
            hub: hub.clone(),
            conn,
            identifier,
        })
    });
    let out = f();
    RUNNING.with(|r| *r.borrow_mut() = prev);
    out
}

/// Runs `f` with its output kept from RCON.
pub fn quiet<R>(f: impl FnOnce() -> R) -> R {
    let prev = QUIET.with(|q| q.replace(true));
    let out = f();
    QUIET.with(|q| *q.borrow_mut() = prev);
    out
}

/// port: RCon.OnMessage — one line of console output, to the running command's client or to all.
#[crate::probe::hit]
pub fn console_line(message: &str, kind: LogType) {
    if QUIET.with(|q| *q.borrow()) {
        return;
    }
    let targeted = RUNNING.with(|r| {
        r.borrow().as_ref().map(|run| {
            let json = Response::new(message, run.identifier, kind, Some("")).to_json();
            run.hub.send(run.conn, json);
        })
    });
    if targeted.is_some() {
        return;
    }
    let hubs: Vec<Arc<Hub>> = {
        let hubs = HUBS.lock().unwrap_or_else(|e| e.into_inner());
        hubs.iter().filter_map(Weak::upgrade).collect()
    };
    if hubs.iter().all(|h| h.client_count() == 0) {
        return;
    }
    let json = Response::new(message, 0, kind, Some("")).to_json();
    for h in hubs {
        h.broadcast(json.clone());
    }
}

/// port: RCon.Broadcast — Identifier -1, blank messages skipped; while a command runs, only its
/// client gets it.
#[crate::probe::hit]
pub fn broadcast(hub: &Hub, kind: LogType, message: &str) {
    if message.trim().is_empty() {
        return;
    }
    let json = || Response::new(message, -1, kind, None).to_json();
    let targeted = RUNNING.with(|r| r.borrow().as_ref().map(|run| run.hub.send(run.conn, json())));
    if targeted.is_none() && hub.client_count() > 0 {
        hub.broadcast(json());
    }
}

/// The tracing layer `main` installs beside the fmt layer: every event that passes the filter.
pub struct Layer;

impl<S: Subscriber> tracing_subscriber::Layer<S> for Layer {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let kind = match *event.metadata().level() {
            Level::ERROR => LogType::Error,
            Level::WARN => LogType::Warning,
            _ => LogType::Generic,
        };
        let mut text = Text::default();
        event.record(&mut text);
        console_line(&text.0, kind);
    }
}

/// The event's message, then its other fields as ` key=value`.
#[derive(Default)]
struct Text(String);

impl Visit for Text {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            let rest = std::mem::take(&mut self.0);
            _ = write!(self.0, "{value:?}{rest}");
        } else {
            _ = write!(self.0, " {}={value:?}", field.name());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rcon::bans::Bans;
    use tracing_subscriber::layer::SubscriberExt;

    /// (Message, Identifier, Type) of everything queued; parallel tests' console lines may be among them.
    fn drain(rx: &mut tokio::sync::mpsc::Receiver<Arc<str>>) -> Vec<(String, i64, String)> {
        std::iter::from_fn(|| rx.try_recv().ok())
            .map(|j| serde_json::from_str::<serde_json::Value>(&j).unwrap())
            .map(|v| (v["Message"].as_str().unwrap().to_owned(), v["Identifier"].as_i64().unwrap(), v["Type"].as_str().unwrap().to_owned()))
            .collect()
    }

    #[test]
    fn logs_broadcast_and_command_output_goes_to_its_client() {
        let hub = Hub::new(Bans::default());
        register(&hub);
        let (a, mut ra) = hub.add("127.0.0.1".parse().unwrap());
        let (_b, mut rb) = hub.add("127.0.0.1".parse().unwrap());
        let sub = tracing_subscriber::registry().with(Layer);
        tracing::subscriber::with_default(sub, || {
            tracing::warn!(n = 3, "rcon log test");
            replying_to(&hub, a, 9, || tracing::info!("rcon log inside"));
            quiet(|| tracing::info!("rcon log hidden"));
        });
        let (a, b) = (drain(&mut ra), drain(&mut rb));
        let warn = ("rcon log test n=3".to_owned(), 0, "Warning".to_owned());
        assert!(a.contains(&warn) && b.contains(&warn));
        assert!(a.contains(&("rcon log inside".to_owned(), 9, "Generic".to_owned())));
        assert!(!a.iter().chain(&b).any(|m| m.0 == "rcon log hidden"));
        assert!(!b.iter().any(|m| m.0 == "rcon log inside"));
    }
}
