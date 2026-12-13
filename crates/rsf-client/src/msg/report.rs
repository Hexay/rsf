//! Replays tap captures (docs/net/TAP.md) through the message layer and counts what it
//! understood: the numbers behind docs/client/MESSAGES.md and the `msg` gate check.

use std::collections::{BTreeMap, HashMap};
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

use rsf_net::tap::{Line, parse_line};
use rsf_net::{Direction, Packet};

use super::session::Stats;
use super::{ConsoleEvent, Depth, Session, census, console, decode, typed};
use crate::world::EntityCache;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Seen {
    pub seen: u64,
    pub errors: u64,
    pub first_error: Option<String>,
}

impl Seen {
    fn add(&mut self, error: Option<String>) {
        self.seen += 1;
        if let Some(e) = error {
            self.errors += 1;
            self.first_error.get_or_insert(e);
        }
    }
}

#[derive(Debug, Default)]
pub struct Tally {
    /// Capture directory names, in replay order.
    pub captures: Vec<String>,
    /// Client-bound RPCs by wire id.
    pub rpc: HashMap<u32, Seen>,
    /// Client-bound messages by `Message.Type` name; an error = rsf-net could not decode it.
    pub messages: BTreeMap<String, Seen>,
    /// Console commands the server ran on clients, by name; an error = a typed one misread.
    pub console: BTreeMap<String, Seen>,
    /// Server-bound RPCs by wire id and console commands by name, as clients sent them.
    pub sent_rpc: HashMap<u32, u64>,
    pub sent_console: BTreeMap<String, u64>,
    /// The sessions' own counters, summed.
    pub stats: Stats,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
    /// Census names, and how many of them have a typed decoder.
    pub named: usize,
    pub named_typed: usize,
    /// RPC kinds seen in the captures, and how many of them are typed.
    pub kinds_seen: usize,
    pub kinds_typed: usize,
    pub rpc_messages: u64,
    pub typed: u64,
    pub layout: u64,
    pub unknown: u64,
    pub errors: u64,
    pub console_messages: u64,
    pub console_typed: u64,
}

/// `<root>/*/tap.jsonl`, in name order.
pub fn captures(root: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("tap.jsonl"))
        .filter(|p| p.is_file())
        .collect();
    found.sort();
    found
}

pub fn depth_of(id: u32) -> Option<Depth> {
    let named = census().get(id)?;
    Some(if typed().any(|d| d.name.eq_ignore_ascii_case(&named.name)) { Depth::Typed } else { Depth::Layout })
}

pub fn console_is_typed(name: &str) -> bool {
    !matches!(console::parse(name), Ok(ConsoleEvent::Other { .. }))
}

impl Tally {
    /// Replays one capture: every packet through rsf-net, every client-bound one through a
    /// fresh [`Session`].
    pub fn add_capture(&mut self, path: &Path) -> io::Result<()> {
        let label = path.parent().and_then(Path::file_name).map(|n| n.to_string_lossy().into_owned());
        self.captures.push(label.unwrap_or_default());
        let mut cache = EntityCache::new(0);
        let mut session = Session::default();
        for line in BufReader::new(File::open(path)?).lines() {
            let Ok(Line::Packet(rec)) = parse_line(&line?) else { continue };
            if rec.dir == "in" {
                self.sent(&rec.raw);
                continue;
            }
            let packet = Packet::decode(Direction::ServerToClient, &rec.raw);
            self.messages.entry(rec.ty).or_default().add(packet.as_ref().err().map(ToString::to_string));
            let Ok(packet) = packet else { continue };
            match &packet {
                Packet::RpcMessage(m) => {
                    let error = decode(m).and_then(|d| d.err()).map(|e| e.error.to_string());
                    self.rpc.entry(m.name_id).or_default().add(error);
                }
                Packet::ConsoleCommandS2C(c) => {
                    let name = console::split(&c.0).0;
                    self.console.entry(name).or_default().add(console::parse(&c.0).err().map(|e| e.reason.to_owned()));
                }
                _ => {}
            }
            cache.apply(&packet);
            session.apply(&cache, &packet);
            session.drain_events().for_each(drop);
        }
        let (total, s) = (&mut self.stats, session.stats);
        total.rpcs += s.rpcs;
        total.typed += s.typed;
        total.layout += s.layout;
        total.unknown += s.unknown;
        total.errors += s.errors;
        Ok(())
    }

    fn sent(&mut self, raw: &[u8]) {
        match Packet::decode(Direction::ClientToServer, raw) {
            Ok(Packet::RpcMessage(m)) => *self.sent_rpc.entry(m.name_id).or_default() += 1,
            Ok(Packet::ConsoleCommandC2S(c)) => *self.sent_console.entry(console::split(&c.0).0).or_default() += 1,
            _ => {}
        }
    }

    pub fn totals(&self) -> Totals {
        let named = census().len();
        let named_typed = typed().filter(|d| census().by_name(d.name).is_some()).count();
        let seen_typed = |id: &u32| depth_of(*id) == Some(Depth::Typed);
        let rpc_errors: u64 = self.rpc.values().map(|s| s.errors).sum();
        let console_errors: u64 = self.console.values().map(|s| s.errors).sum();
        Totals {
            named,
            named_typed,
            kinds_seen: self.rpc.len(),
            kinds_typed: self.rpc.keys().filter(|id| seen_typed(id)).count(),
            rpc_messages: self.stats.rpcs,
            typed: self.stats.typed,
            layout: self.stats.layout,
            unknown: self.stats.unknown,
            errors: rpc_errors + console_errors,
            console_messages: self.console.values().map(|s| s.seen).sum(),
            console_typed: self.console.iter().filter(|(name, _)| console_is_typed(name)).map(|(_, s)| s.seen - s.errors).sum(),
        }
    }

    /// The gate's summary line (tools/client-gate.sh `check_msg` reads the numbers by name).
    pub fn summary(&self) -> String {
        let t = self.totals();
        format!(
            "msg taps: {} captures, {} rpc messages, {} typed, {} layout, {} unknown, {} errors, {} kinds seen, {} kinds typed, {} console, {} console typed; census {} names, {} typed",
            self.captures.len(),
            t.rpc_messages,
            t.typed,
            t.layout,
            t.unknown,
            t.errors,
            t.kinds_seen,
            t.kinds_typed,
            t.console_messages,
            t.console_typed,
            t.named,
            t.named_typed,
        )
    }

    /// Census names without a typed decoder: (name, seen in captures, layouts, a writer), the
    /// most seen first.
    pub fn open(&self) -> Vec<(String, u64, String, String)> {
        let mut rows: Vec<_> = census()
            .names()
            .into_iter()
            .filter(|n| depth_of(n.id) != Some(Depth::Typed))
            .map(|n| {
                let layouts: Vec<String> = n.sent.iter().map(|s| layout_label(&s.layout)).collect();
                let seen = self.rpc.get(&n.id).map_or(0, |s| s.seen);
                (n.name.clone(), seen, layouts.join(" | "), n.callers().next().unwrap_or_default().to_owned())
            })
            .collect();
        rows.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
        rows
    }
}

pub fn layout_label(layout: &[super::Kind]) -> String {
    format!("({})", layout.iter().map(super::Kind::label).collect::<Vec<_>>().join(", "))
}
