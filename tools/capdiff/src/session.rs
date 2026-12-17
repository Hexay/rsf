//! Loads a tap capture and cuts one player session out of it, every packet decoded and labelled.
//!
//! A player session is a connection (not the RustRelay fake) that got `Approved`. The vanilla tap
//! writes a multi-recipient packet once under its first recipient, and the fake spectator
//! subscribes first, so packets the player shared with it appear as `fake` lines with `to >= 2`;
//! those inside the session's time window are attributed to it (`shared`) when no other player
//! session overlaps that window.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::sync::Arc;

use rsf_net::tap::{self, Record};
use rsf_net::{Direction, Packet};

use crate::names::Names;

pub struct Pkt {
    /// Seconds since the session's first packet.
    pub t: f64,
    pub dir: Direction,
    pub ty: String,
    pub len: usize,
    /// A client packet's bytes (the replay resends them); empty for server sends, which are
    /// most of a capture and only read decoded.
    pub raw: Vec<u8>,
    /// Shared with every other session cut from the same [`decode_all`] (one decode per line).
    pub decoded: Option<Arc<Packet>>,
    pub shared: bool,
    pub label: String,
    /// A server send the tap logged with no recipient (`global` only): e.g. an owner RPC of an NPC.
    pub unheard: bool,
    /// A client packet's vanilla frame start (`tap::Frame::start`), on `t`'s clock.
    pub frame_t: Option<f64>,
    /// That frame's `Time.time` (`tap::Frame::time`).
    pub frame_time: Option<f32>,
    /// The tap stamped that frame (`f`/`tt`), not [`rsf_net::tap::Frame::derived`].
    pub frame_stamped: bool,
    /// A server send's vanilla frame `Time.time` (`tap::SendFrame::time`).
    pub send_time: Option<f32>,
    /// The line's connection (`tap::Record::conn`): a single-recipient server send's recipient,
    /// a broadcast's first one.
    pub conn: u64,
}

impl Pkt {
    pub fn packet(&self) -> Option<&Packet> {
        self.decoded.as_deref()
    }
}

pub struct Session {
    pub conn: u64,
    /// Capture time (unix seconds) of the session's first packet; `Pkt::t` counts from it.
    pub start: f64,
    pub userid: u64,
    pub own_id: Option<u64>,
    pub packets: Vec<Pkt>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub enum Select {
    Index(usize),
    Last,
    Conn(u64),
}

impl Select {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s {
            "first" => Ok(Self::Index(0)),
            "last" => Ok(Self::Last),
            _ if s.starts_with('#') => s[1..]
                .parse::<usize>()
                .map(|i| Self::Index(i.saturating_sub(1)))
                .map_err(|e| format!("session {s}: {e}")),
            _ => s
                .parse()
                .map(Self::Conn)
                .map_err(|e| format!("session {s}: {e}")),
        }
    }
}

/// A `rsf.mark` marker record (`rsf_net::tap::Line::Mark`).
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    pub t: f64,
    pub label: String,
    /// Vanilla's last net id given at the mark (newer captures).
    pub uid: Option<u64>,
}

pub fn load(path: &str) -> Result<Vec<Record>, String> {
    load_with_marks(path).map(|(recs, _)| recs)
}

/// The packet records and the `rsf.mark` markers, each in file order.
pub fn load_with_marks(path: &str) -> Result<(Vec<Record>, Vec<Mark>), String> {
    load_all(path).map(|(recs, marks, _)| (recs, marks))
}

/// A tap `spawn` record (`rsf_net::tap::Line::Spawn`): capture time (unix s), net id, prefab id,
/// Spawnable.Population's FilenameStringId.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spawn {
    pub t: f64,
    pub uid: u64,
    pub prefab: u32,
    pub load: bool,
    pub pop: Option<u32>,
}

/// A capture's packet records, marks and spawn records, each in file order.
pub type Loaded = (Vec<Record>, Vec<Mark>, Vec<Spawn>);

/// [`load_with_marks`] plus the spawn records (none in captures before 2026-11-21).
pub fn load_all(path: &str) -> Result<Loaded, String> {
    let file = File::open(path).map_err(|e| format!("{path}: {e}"))?;
    let (mut out, mut marks, mut spawns) = (Vec::new(), Vec::new(), Vec::new());
    for (i, line) in BufReader::new(file).lines().enumerate() {
        let line = line.map_err(|e| format!("{path}:{}: {e}", i + 1))?;
        if line.trim().is_empty() {
            continue;
        }
        // Records of other kinds (rsf_net::tap::Line::Other) are not traffic.
        match tap::parse_line(&line).map_err(|e| format!("{path}:{}: {e}", i + 1))? {
            tap::Line::Packet(r) => out.push(r),
            tap::Line::Mark { t, label, uid } => marks.push(Mark { t, label, uid }),
            tap::Line::Spawn { t, uid, prefab, load, pop } => spawns.push(Spawn { t, uid, prefab, load, pop }),
            tap::Line::Other => {}
        }
    }
    tap::group_frames(&mut out);
    Ok((out, marks, spawns))
}

/// Which multi-recipient lines without a recipient list (`Record::conns`) a session takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shared {
    /// The fake spectator's lines in its time window, unless another player session overlaps.
    Alone,
    /// Every line under another recipient in its time window (several replayed sessions: what
    /// went to whom is unknown, and players playing together mostly share their broadcasts).
    All,
}

/// `(conn, first t, last t)` of every player session, in start order.
pub fn player_sessions(recs: &[Record]) -> Vec<(u64, f64, f64)> {
    let mut v: Vec<(u64, f64, f64)> = Vec::new();
    for r in recs.iter().filter(|r| !r.fake && r.conn != 0) {
        match v.iter_mut().find(|s| s.0 == r.conn) {
            Some(s) => s.2 = r.t,
            None => v.push((r.conn, r.t, r.t)),
        }
    }
    v.retain(|s| {
        recs.iter()
            .any(|r| r.conn == s.0 && r.dir == "out" && r.ty == "Approved")
    });
    v
}

pub fn select(recs: &[Record], which: Select, names: &Names) -> Result<Session, String> {
    cut(recs, which, names, Shared::Alone, |_, r| decode(r))
}

/// `select`, attributing recipient-less multi-recipient lines per `mode`, with `decoded` = [`decode_all`]`(recs)`.
pub fn select_shared(recs: &[Record], decoded: &[Option<Arc<Packet>>], which: Select, names: &Names, mode: Shared) -> Result<Session, String> {
    cut(recs, which, names, mode, |i, _| decoded.get(i).cloned().flatten())
}

/// Each line's decoded packet (`None`: it doesn't decode), for sessions that share them.
pub fn decode_all(recs: &[Record]) -> Vec<Option<Arc<Packet>>> {
    recs.iter().map(decode).collect()
}

fn direction(r: &Record) -> Direction {
    if r.dir == "in" { Direction::ClientToServer } else { Direction::ServerToClient }
}

fn decode(r: &Record) -> Option<Arc<Packet>> {
    Packet::decode(direction(r), &r.raw).ok().map(Arc::new)
}

/// The session `which`; `decode(i, recs[i])` gives line i's packet.
fn cut(recs: &[Record], which: Select, names: &Names, mode: Shared, decode: impl Fn(usize, &Record) -> Option<Arc<Packet>>) -> Result<Session, String> {
    let sessions = player_sessions(recs);
    let found = match which {
        Select::Index(i) => sessions.get(i),
        Select::Last => sessions.last(),
        Select::Conn(c) => sessions.iter().find(|s| s.0 == c),
    };
    let &(conn, start, end) = found.ok_or_else(|| {
        format!(
            "no player session {which:?}; have {:?}",
            sessions.iter().map(|s| s.0).collect::<Vec<_>>()
        )
    })?;
    let overlap = sessions
        .iter()
        .any(|s| s.0 != conn && s.1 <= end && s.2 >= start);
    let mut notes = Vec::new();
    if overlap && mode == Shared::Alone {
        notes.push("another player session overlaps: shared broadcasts not attributed".into());
    }
    let mut packets = Vec::new();
    for (i, r) in recs.iter().enumerate() {
        let listed = r.conns.contains(&conn);
        let mine = (r.conn == conn && !r.fake) || listed;
        let unlisted = r.conns.is_empty() && r.to >= 2 && r.t >= start && r.t <= end;
        let shared = !listed
            && unlisted
            && match mode {
                Shared::Alone => !overlap && r.fake,
                Shared::All => r.fake || r.conn != conn,
            };
        if !(mine || shared) {
            continue;
        }
        let dir = direction(r);
        packets.push(Pkt {
            t: r.t - start,
            dir,
            ty: r.ty.clone(),
            len: r.raw.len(),
            decoded: decode(i, r),
            raw: client_raw(dir, &r.raw),
            shared,
            label: String::new(),
            unheard: false,
            frame_t: r.frame.map(|f| f.start - start),
            frame_time: r.frame.map(|f| f.time),
            frame_stamped: r.frame.is_some_and(|f| !f.derived()),
            send_time: r.send.map(|s| s.time),
            conn: r.conn,
        });
    }
    let userid = packets
        .iter()
        .find_map(|p| match p.packet() {
            Some(Packet::GiveUserInformation(g)) => Some(g.userid),
            _ => None,
        })
        .unwrap_or(0);
    let mut s = Session {
        conn,
        start,
        userid,
        own_id: None,
        packets,
        notes,
    };
    s.own_id = s.packets.iter().find_map(|p| own_entity_id(p, userid));
    let own = s.own_id;
    for p in &mut s.packets {
        p.label = label(p, own, names);
    }
    Ok(s)
}

/// Each connection's userid, from the GiveUserInformation it sent (`Pkt::conn` → userid).
pub fn users(packets: &[Pkt]) -> std::collections::HashMap<u64, u64> {
    packets
        .iter()
        .filter_map(|p| match p.packet() {
            Some(Packet::GiveUserInformation(g)) if p.dir == Direction::ClientToServer => Some((p.conn, g.userid)),
            _ => None,
        })
        .collect()
}

fn client_raw(dir: Direction, raw: &[u8]) -> Vec<u8> {
    if dir == Direction::ClientToServer { raw.to_vec() } else { Vec::new() }
}

/// Every line of the capture as one stream, from its first line: what the server sent anyone
/// (each send once: the tap writes a broadcast under its first recipient) and every client's
/// packets. No own player. `decoded` = [`decode_all`]`(recs)`.
pub fn global(recs: &[Record], decoded: &[Option<Arc<Packet>>], names: &Names) -> Session {
    let start = recs.first().map_or(0.0, |r| r.t);
    let packets = recs
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let dir = direction(r);
            let mut p = Pkt {
                t: r.t - start,
                dir,
                ty: r.ty.clone(),
                len: r.raw.len(),
                decoded: decoded.get(i).cloned().flatten(),
                raw: client_raw(dir, &r.raw),
                shared: r.to >= 2,
                label: String::new(),
                unheard: dir == Direction::ServerToClient && r.to == 0,
                frame_t: r.frame.map(|f| f.start - start),
                frame_time: r.frame.map(|f| f.time),
                frame_stamped: r.frame.is_some_and(|f| !f.derived()),
                send_time: r.send.map(|s| s.time),
                conn: r.conn,
            };
            p.label = label(&p, None, names);
            p
        })
        .collect();
    Session { conn: 0, start, userid: 0, own_id: None, packets, notes: Vec::new() }
}

fn own_entity_id(p: &Pkt, userid: u64) -> Option<u64> {
    match p.packet() {
        Some(Packet::Entities(e)) => {
            let bp = e.entity.base_player.as_ref()?;
            // Metabolism is owner-only: a dead sleeper of an earlier session shares the userid.
            (bp.userid == userid && bp.metabolism.is_some()).then(|| e.entity.base_networkable.as_ref().map(|n| n.uid.0))?
        }
        _ => None,
    }
}

/// `dir Type`, with own/other for entity traffic and the RPC name.
fn label(p: &Pkt, own: Option<u64>, names: &Names) -> String {
    let dir = match p.dir {
        Direction::ServerToClient => "out",
        Direction::ClientToServer => "in",
    };
    let whose = |id: u64| if Some(id) == own { "own" } else { "other" };
    let detail = match p.packet() {
        Some(Packet::Entities(e)) => {
            let id = e.entity.base_networkable.as_ref().map_or(0, |n| n.uid.0);
            format!("({})", whose(id))
        }
        Some(Packet::EntityPosition(e)) => format!("({})", whose(e.id)),
        Some(Packet::RpcMessage(r)) => format!(" {}({})", names.get(r.name_id), whose(r.entity)),
        _ => String::new(),
    };
    format!("{dir} {}{detail}", p.ty)
}

impl Session {
    /// Index of the first packet matching `label`.
    pub fn find(&self, label: &str) -> Option<usize> {
        self.packets.iter().position(|p| p.label == label)
    }

    /// Packets through the own player's FinishLoading RPC plus the EnterGame packets right after
    /// it (the rest of that network frame), or all of them if it never came.
    pub fn through_spawn(&self) -> &[Pkt] {
        let Some(i) = self.find("out RPCMessage finishloading(own)") else {
            return &self.packets;
        };
        let t = self.packets[i].t;
        let end = self.packets[i..]
            .iter()
            .position(|p| p.dir == Direction::ClientToServer || p.t > t + 0.05)
            .map_or(self.packets.len(), |n| i + n);
        &self.packets[..end]
    }
}
