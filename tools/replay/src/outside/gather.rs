//! One connection's server packets on both sides, each with what align.rs did with it.

use std::collections::HashMap;

use capdiff::names::Names;
use capdiff::session::{Pkt, Session};
use rsf_net::{Direction, Packet};

use crate::events::{Event, Events, NEAR_SPAWN, NOISE};
use crate::upstream::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// In an action's window, with a key: align.rs compared it.
    Judged,
    /// A spawn no window looks at.
    Far,
    Open,
    /// Movement, group changes, `events::NOISE` and other messages: counted, never compared.
    Ambient,
}

#[derive(Debug, Clone)]
pub struct Ev {
    /// Seconds after the side's FinishLoading.
    pub t: f64,
    /// Index into [`Raw::kinds`].
    pub kind: u32,
    pub id: u64,
    pub class: Class,
    /// Actions begun by then: 0 is before the first.
    pub stretch: u32,
    /// The tap didn't record who got it (`Pkt::shared`).
    pub unlisted: bool,
}

#[derive(Debug, Default)]
pub struct Side {
    pub own: Option<u64>,
    /// FinishLoading, unix seconds.
    pub origin: f64,
    pub evs: Vec<Ev>,
}

/// `sides`: vanilla, ours.
#[derive(Debug, Default)]
pub struct Raw {
    pub sides: [Side; 2],
    pub kinds: Vec<String>,
}

/// One side of a life: its actions' windows and `[start, end)`, on the session's clock.
pub struct Half<'a> {
    pub session: &'a Session,
    pub events: &'a Events,
    pub spans: Vec<Span>,
    pub start: f64,
    pub end: f64,
}

#[derive(Default)]
struct Kinds {
    list: Vec<String>,
    index: HashMap<String, u32>,
}

impl Kinds {
    fn id(&mut self, k: &str) -> u32 {
        if let Some(&i) = self.index.get(k) {
            return i;
        }
        let i = self.list.len() as u32;
        self.list.push(k.to_owned());
        self.index.insert(k.to_owned(), i);
        i
    }
}

pub fn gather(halves: [Half; 2], names: &Names) -> Raw {
    let mut kinds = Kinds::default();
    let sides = halves.map(|h| side(&h, names, &mut kinds));
    Raw { sides, kinds: kinds.list }
}

fn side(h: &Half, names: &Names, kinds: &mut Kinds) -> Side {
    let own = h.session.own_id;
    let mut made = h.events.events.iter().peekable();
    let mut evs = Vec::new();
    for p in h.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
        let ev = made.next_if(|e| e.t == p.t && is_of(e, p, names));
        if p.t < h.start || p.t >= h.end {
            continue;
        }
        let stretch = h.spans.partition_point(|s| s.from <= p.t);
        let (kind, id, class) = match ev {
            Some(e) => (kinds.id(&e.kind), e.entity, class(e, h.events, stretch.checked_sub(1).map(|n| h.spans[n]))),
            None => plain(p, own, names, kinds),
        };
        evs.push(Ev { t: p.t - h.start, kind, id, class, stretch: stretch as u32, unlisted: p.shared });
    }
    debug_assert!(made.peek().is_none(), "an event without its packet");
    Side { own, origin: h.session.start + h.start, evs }
}

/// Whether `events::collect` made `e` of `p` (at most one per packet, in packet order).
fn is_of(e: &Event, p: &Pkt, names: &Names) -> bool {
    let starts = |k: &str| e.kind.starts_with(k);
    match p.packet() {
        Some(Packet::EntityPosition(x)) => e.entity == x.id && starts("position "),
        Some(Packet::Entities(x)) => {
            x.entity.base_networkable.as_ref().is_some_and(|n| n.uid.0 == e.entity) && (e.kind == "update" || starts("spawn "))
        }
        Some(Packet::EntityDestroy(x)) => e.entity == x.id && starts("destroy"),
        Some(Packet::RpcMessage(r)) => e.entity == r.entity && e.kind.strip_prefix("rpc ") == Some(&names.get(r.name_id)),
        Some(Packet::ConsoleCommandS2C(_)) => starts("note.inv") || starts("console"),
        Some(Packet::Effect(_)) => starts("effect "),
        Some(Packet::VoiceDataS2C(_)) => starts("voice "),
        _ => false,
    }
}

/// `span`: the window of the action before `e`, which holds it or has closed.
fn class(e: &Event, events: &Events, span: Option<Span>) -> Class {
    if e.dist > NEAR_SPAWN {
        return Class::Far;
    }
    match span {
        Some(s) if e.t < s.to && events.key(e, s.target).is_some() => Class::Judged,
        _ => Class::Open,
    }
}

/// A packet events.rs makes nothing of.
fn plain(p: &Pkt, own: Option<u64>, names: &Names, kinds: &mut Kinds) -> (u32, u64, Class) {
    let (kind, id, class) = match p.packet() {
        Some(Packet::EntityFlags(f)) => ("flags", f.id, Class::Open),
        Some(Packet::SyncVar(v)) => ("syncvar", v.entity, Class::Open),
        Some(Packet::PackedSyncVar(v)) => ("syncvar", v.entity, Class::Open),
        // events.rs skips the own player's updates, and a snapshot without an id.
        Some(Packet::Entities(e)) => match &e.entity.base_networkable {
            Some(n) if Some(n.uid.0) == own => ("update", n.uid.0, Class::Open),
            _ => ("snapshot without an id", 0, Class::Ambient),
        },
        Some(Packet::EntityPosition(x)) => ("position", x.id, Class::Ambient),
        Some(Packet::RpcMessage(r)) => {
            let name = names.get(r.name_id);
            debug_assert!(NOISE.contains(&name.as_str()), "{name}: an RPC events.rs dropped");
            return (kinds.id(&format!("rpc {name}")), r.entity, Class::Ambient);
        }
        Some(_) => (p.ty.as_str(), 0, Class::Ambient),
        None => return (kinds.id(&format!("undecoded {}", p.ty)), 0, Class::Ambient),
    };
    (kinds.id(kind), id, class)
}
