//! Lockstep for several clients in one sim (`fast.rs` for one). Each member is its own
//! connection; its life packets run on one clock shared by all, so their relative timing is
//! vanilla's: the lead's FinishLoading (or, for a marker window, the moment every player already
//! in game has rejoined) is the pins' clock origin. Later joiners connect so that their Ready
//! lands at vanilla's offset from the lead's. See docs/net/replay/SESSIONS.md § Several sessions.

use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use bevy_ecs::prelude::Entity;
use bytes::Bytes;
use capdiff::names::Names;
use rsf_server::ServerConfig;
use rsf_server::entity::player::Player;
use rsf_server::net::{ConnId, NetEvent};

use crate::client::{Anchor, Client, Clock, Item, JOIN_TIMEOUT, LINGER, Outcome, queue};
use crate::end_save::EndSave;
use crate::idmap::IdPairs;
use crate::fast::{BYE_GAP, InFlight, LATENCY, Lockstep};
use crate::group::{Group, Member};
use crate::inject::Inject;
use crate::server::LogSink;

/// Our handshake (connect → Ready) takes this long: a joiner connects this much before its Ready
/// is due.
const HANDSHAKE: f64 = 0.004;

struct Seat<'a> {
    m: &'a Member,
    c: Client<'a>,
    queue: Vec<(Item, f64, Anchor)>,
    injects: &'a [Inject],
    next: usize,
    conn: ConnId,
    connected: bool,
    /// Its disconnect is on the wire (or it was kicked).
    gone: bool,
}

impl Seat<'_> {
    /// When the next item is due: a life packet the tap stamped with a frame on the recorded grid
    /// (on the stepping grid, a `frames.rs`-derived one too) arrives no later than that frame's
    /// start (docs/net/replay/SESSIONS.md § Several sessions, stamped frames).
    fn due(&self, w: &bevy_ecs::world::World) -> Option<f64> {
        let (it, t, a) = *self.queue.get(self.next)?;
        let d = self.c.due(t, a, &self.m.life)?;
        let Item::Packet(i) = it else { return Some(d) };
        let p = &self.m.plan.session.packets[i];
        let stepping = w.get_resource::<rsf_server::clocks::grid::FrameGrid>().is_some_and(|g| g.steps());
        if a != Anchor::FinishLoading || !(p.frame_stamped || stepping && p.frame_time.is_some()) {
            return Some(d);
        }
        Some(frame_due(w, p.frame_time).map_or(d, |f| d.min(f.max(self.c.fl_at.unwrap_or(0.0)))))
    }

    /// Vanilla's capture time of the next packet: one frame's packets share a due time, and
    /// vanilla handled them in arrival order.
    fn arrival(&self) -> f64 {
        match self.queue.get(self.next) {
            Some(&(Item::Packet(i), _, _)) => self.m.plan.session.start + self.m.plan.session.packets[i].t,
            _ => f64::INFINITY,
        }
    }

    fn done(&self) -> bool {
        self.gone || (self.next == self.queue.len() && self.m.leaves.is_none())
    }
}

pub struct MultiOutcome {
    /// Per member, in the group's order.
    pub seats: Vec<Outcome>,
    /// Unix seconds on our side of the pins' clock origin.
    pub origin: Option<f64>,
    /// Per member, the ids it paired (`--save-end` only; else empty).
    pub pairs: Vec<IdPairs>,
}

/// `injects`: each member's server-console commands (`inject.rs`), in the group's order.
/// `save`: ours' end-of-window save, written on the way (`end_save.rs`). `kept`: the newest id
/// alive at the window's start (`Remap::fresh_above`).
pub fn run(
    cfg: ServerConfig,
    g: &Group,
    (injects, kept): (&[Vec<Inject>], u64),
    names: &Names,
    sink: &LogSink,
    mut save: Option<&mut EndSave>,
) -> Result<MultiOutcome, String> {
    sink.set_clock(Some(crate::fast::EPOCH));
    let mut ls = Lockstep::boot(cfg)?;
    let mut seats: Vec<Seat> = g
        .members
        .iter()
        .zip(injects)
        .map(|(m, inj)| {
            let mut c = Client::new(&m.plan, names);
            c.fresh_above(kept);
            c.shared = Clock::Pending;
            c.compress_join = m.preconnected;
            let queue = queue(&m.plan, &m.life, None, inj);
            Seat { m, c, queue, injects: inj, next: 0, conn: ConnId(m.guid), connected: false, gone: false }
        })
        .collect();
    let origin = drive(&mut ls, g, &mut seats, sink, save.as_deref_mut());
    sink.set_clock(None);
    let origin = origin?;
    let pairs = match save {
        Some(_) => seats.iter_mut().map(|s| s.c.id_pairs(s.m.life.end)).collect(),
        None => Vec::new(),
    };
    Ok(MultiOutcome { seats: seats.into_iter().map(|s| s.c.finish()).collect(), origin, pairs })
}

/// When `s` connects, sim seconds: at once for the lead and players already in game, else its
/// vanilla Ready's frame start's offset from the reference Ready `(ours, vanilla unix)` once that
/// is known, so the Ready lands one packet delay after it as every client packet does (earlier,
/// LifeStoryUpdate counted the frame before the join). On vanilla's frame grid the Ready lands on
/// the frame that handled it instead: `frame_t` is an arrival stamp, up to a frame before that
/// frame, and a Ready a hair early misses its pinned admit (pilot-s2-r2's 115.54 net_env send).
/// It lands on that frame's step itself, so Net.sv.Cycle's ClientReady precedes the frame's work
/// as in vanilla; a hair late gets its own step after it (clocks5-hunt-s3-tt's relations run).
fn connect_at(s: &Seat, g: &Group, reference: Option<(f64, f64)>, lead: bool, w: &bevy_ecs::world::World) -> Option<f64> {
    if s.m.preconnected || (lead && !g.windowed) {
        return Some(0.0);
    }
    let (ours, van) = reference?;
    let grid = w.get_resource::<rsf_server::clocks::grid::FrameGrid>();
    if let Some(f) = s.m.plan.ready_time().and_then(|tt| grid?.at_time(tt)) {
        // Gotcha: the handshake's hops add whole Durations to `secs` of this, which round-trips
        // exactly here (f64 resolves ~1e-14 s), so the Ready arrives at `f` to the nanosecond.
        return f.checked_sub(Duration::from_secs_f64(HANDSHAKE)).map(|c| c.as_secs_f64());
    }
    Some((ours + s.m.plan.session.start + s.m.plan.ready_frame() - van - HANDSHAKE + LATENCY.as_secs_f64()).max(0.0))
}

/// When a client packet of vanilla frame `tt` is due so that it arrives at that frame's start on
/// the recorded frame grid; `None` off the grid.
fn frame_due(w: &bevy_ecs::world::World, tt: Option<f32>) -> Option<f64> {
    let f = w.get_resource::<rsf_server::clocks::grid::FrameGrid>()?.at_time(tt?)?;
    Some(f.checked_sub(LATENCY)?.as_secs_f64())
}

fn drive(ls: &mut Lockstep, g: &Group, seats: &mut [Seat], sink: &LogSink, mut save: Option<&mut EndSave>) -> Result<Option<f64>, String> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, 50_000));
    let secs = |s: f64| Duration::from_secs_f64(s.max(0.0));
    let mut wire = InFlight::default();
    let mut origin: Option<f64> = None;
    let mut linger_until: Option<Duration> = None;
    let mut idle_since = ls.now;
    let gap = save.as_deref().map_or(0.0, |s| s.end_gap(ls.sim.world()));
    let preroll = ls.now + save.as_deref().and_then(|s| s.preroll).map_or(Duration::ZERO, |(p, _)| secs(p - gap));
    loop {
        let reference = if g.windowed {
            origin.map(|o| (o, g.origin()))
        } else {
            let lead = &seats[0];
            lead.c.ready_at.map(|r| (r, lead.m.plan.session.start + lead.m.plan.ready))
        };
        // The earliest thing a client does next: (seat, connect?, due).
        let mut due: Option<(usize, bool, f64)> = None;
        for (i, s) in seats.iter().enumerate() {
            let d = if !s.connected {
                connect_at(s, g, reference, i == 0, ls.sim.world()).map(|d| (i, true, d))
            } else if s.gone {
                None
            } else if s.next < s.queue.len() {
                s.due(ls.sim.world()).map(|d| (i, false, d))
            } else {
                let w = ls.sim.world();
                s.m.leaves.and_then(|t| s.c.due(t, Anchor::FinishLoading, &s.m.life)).map(|d| (i, false, leave_due(w, s.m, d)))
            };
            let first = |d: &(usize, bool, f64), e: (usize, bool, f64)| d.2 < e.2 || (d.2 == e.2 && !d.1 && !e.1 && s.arrival() < seats[e.0].arrival());
            if let Some(d) = d.filter(|d| due.is_none_or(|e| first(d, e))) {
                due = Some(d);
            }
        }
        if seats.iter().all(Seat::done) && linger_until.is_none() {
            linger_until = Some(ls.now + secs(LINGER));
        }
        // Everything due at or before vanilla's save moment has run; the next thing is after it.
        let save_at = save.as_deref().filter(|s| s.pending()).and_then(|s| s.due(origin, g.origin())).map(|d| d + secs(gap));
        // A frame at the window's opening and at the save, so both land on vanilla's clock (on the grid too).
        let exact = [(origin.is_none() && ls.now < preroll).then_some(preroll), save_at.filter(|&at| ls.now < at)];
        let (grid, free) = next_step(ls, &wire, seats);
        let step_at = exact.into_iter().flatten().fold(free, Duration::min).max(ls.now);
        let next = due.map_or(step_at, |x| secs(x.2).max(ls.now).min(step_at));
        if let (Some(at), Some(s)) = (save_at, save.as_deref_mut())
            && next > at
        {
            let unix = ls.unix();
            s.write(ls.sim.world_mut(), unix, false)?;
        }
        if let Some((i, connect, d)) = due.map(|(i, c, d)| (i, c, secs(d).max(ls.now))).filter(|x| x.2 <= step_at) {
            ls.now = d;
            idle_since = d;
            if let Some(&(it, _, _)) = seats[i].queue.get(seats[i].next).filter(|_| !connect) {
                let mut clients: Vec<&mut Client> = seats.iter_mut().map(|s| &mut s.c).collect();
                crate::remote_ids::learn(&mut clients, i, it, ls.sim.world_mut());
            }
            let s = &mut seats[i];
            if connect {
                s.connected = true;
                wire.push(d, NetEvent::Connected { conn: s.conn, addr });
            } else if s.next < s.queue.len() {
                let vanilla = s.arrival();
                if let Some(raw) = s.c.bytes(s.queue[s.next].0, s.injects, ls.unix()) {
                    let ev = NetEvent::Message { conn: s.conn, data: Bytes::from(raw) };
                    if vanilla.is_finite() {
                        wire.push_vanilla(d + LATENCY, vanilla, ev);
                    } else {
                        wire.push(d + LATENCY, ev);
                    }
                }
                s.next += 1;
            } else {
                leave(&mut wire, s, d)?;
            }
            continue;
        }
        let end = match (due, linger_until) {
            (Some(_), _) => Duration::MAX,
            (None, Some(l)) => l,
            (None, None) => idle_since + secs(JOIN_TIMEOUT),
        };
        let end = save_at.map_or(end, |at| end.max(at));
        if step_at > end {
            for s in seats.iter_mut().filter(|s| !s.done()) {
                s.c.out.errors.push(format!("stalled at queue item {} of {}", s.next, s.queue.len()));
            }
            break;
        }
        ls.now = step_at;
        let reach = if grid == Some(step_at) { rsf_server::clocks::grid::REACH } else { Duration::ZERO };
        let events = if reach.is_zero() { wire.take_until(step_at) } else { wire.take_frame(step_at + reach) };
        let (inbound, closed) = ls.step(sink, events);
        let arrive = step_at + LATENCY;
        for (conn, b) in inbound {
            let Some(s) = seats.iter_mut().find(|s| s.conn == conn) else { continue };
            let ready_before = s.c.ready_at;
            if let Some(reply) = s.c.on_packet(&b, arrive.as_secs_f64())? {
                let ev = NetEvent::Message { conn, data: Bytes::from(reply) };
                // the Ready (Approved's reply) keeps its place among its frame's packets
                if s.c.ready_at != ready_before {
                    wire.push_vanilla(arrive + LATENCY, s.m.plan.session.start + s.m.plan.ready, ev);
                } else {
                    wire.push(arrive + LATENCY, ev);
                }
            }
        }
        for s in seats.iter_mut() {
            // A close after its own disconnect is the goodbye, not a kick.
            if closed.contains(&s.conn) && !s.gone {
                s.c.out.kicked.get_or_insert("transport closed: by server".into());
            }
            s.gone |= s.c.out.kicked.is_some();
        }
        if origin.is_none() && step_at >= preroll {
            origin = open_window(ls, g, seats, step_at);
        }
    }
    if let Some(s) = save {
        let unix = ls.unix();
        s.write(ls.sim.world_mut(), unix, true)?;
    }
    for s in seats.iter() {
        if ls.is_open(s.conn) {
            ls.bye(sink, s.conn)?;
        }
    }
    ls.finish(sink);
    Ok(origin.map(|o| ls.base + o))
}

/// The next step of the free clock, or on vanilla's frame grid (`rsf.framegrid`) its next frame
/// (returned first too) and nothing between: packets, pins and ours' timers wait for it. A join's
/// handshake replies are ours' own client's, not vanilla's: they step on arrival, else each round
/// trip waits a frame (a 0.125 s save hitch's at the window's opening).
fn next_step(ls: &Lockstep, wire: &InFlight, seats: &[Seat]) -> (Option<Duration>, Duration) {
    let world = ls.sim.world();
    let grid = rsf_server::clocks::grid::next_after(world, world.resource::<rsf_server::sim::SimTime>().now);
    let joining: Vec<ConnId> = seats.iter().filter(|s| s.connected && !s.gone && s.c.fl_at.is_none()).map(|s| s.conn).collect();
    let free = match grid {
        Some(g) => wire.next_for(|c| joining.contains(&c)).map_or(g, |w| w.min(g)),
        None => wire.next().unwrap_or(Duration::MAX).min(ls.sim.next_deadline()),
    };
    (grid, free)
}

/// Once the reference player is in game — the lead, or for a window every member already in
/// game when it opened — starts the pins' clock and the shared one, and wakes the players who
/// were awake then. Returns the origin, sim seconds.
fn open_window(ls: &mut Lockstep, g: &Group, seats: &mut [Seat], now: Duration) -> Option<f64> {
    let (at, van) = if g.windowed {
        let pre: Vec<&Seat> = seats.iter().filter(|s| s.m.preconnected && !s.gone).collect();
        if pre.iter().any(|s| s.c.fl_at.is_none()) {
            return None;
        }
        (now.as_secs_f64(), g.origin())
    } else {
        let lead = &seats[0];
        (lead.c.fl_at?, lead.m.unix(lead.m.life.finish_loading))
    };
    let world = ls.sim.world_mut();
    rsf_server::populate::pinned::start_clock(world);
    rsf_server::clocks::grid::start(world);
    for s in seats.iter().filter(|s| s.m.awake) {
        let userid = s.m.plan.session.userid;
        let mut q = world.query::<(Entity, &Player)>();
        let found: Vec<Entity> = q.iter(world).filter(|(_, p)| p.userid == userid && p.owner.is_some()).map(|(e, _)| e).collect();
        for e in found {
            rsf_server::entity::player::end_sleeping(world, e);
        }
    }
    for s in seats.iter_mut() {
        s.c.shared = Clock::At(at, van);
    }
    tracing::info!("window open at {at:.3}s (vanilla {van:.3})");
    Some(at)
}

/// When a member whose leave is due at `d` says goodbye: at the start of vanilla's frame (unframed,
/// its stamp is vanilla's last send to it, inside the frame that disconnected it); one
/// that frame's `BasePlayer.ServerCycle` kicked a frame later, when ours has had it to kick it too.
fn leave_due(w: &bevy_ecs::prelude::World, m: &Member, d: f64) -> f64 {
    use rsf_server::clocks::grid;
    let frame = m.leave_frame.and_then(|tt| grid::at_time(w, tt)).or_else(|| grid::floor(w, Duration::from_secs_f64(d.max(0.0)) + LATENCY));
    let at = |g: Duration| (g - LATENCY).as_secs_f64();
    if m.cycle_kick {
        return frame.and_then(|f| grid::next_after(w, f)).map_or_else(|| d + rsf_server::sim::frame_period(w).as_secs_f64(), at);
    }
    frame.map_or(d, at)
}

/// A member's disconnect inside the window: its DisconnectReason, then the transport closing.
fn leave(wire: &mut InFlight, s: &mut Seat, d: Duration) -> Result<(), String> {
    use rsf_net::{DisconnectReason, Payload};
    let bye = DisconnectReason("Disconnected".into()).encode().map_err(|e| e.to_string())?;
    wire.push(d + LATENCY, NetEvent::Message { conn: s.conn, data: Bytes::from(bye) });
    wire.push(d + LATENCY + BYE_GAP, NetEvent::Disconnected { conn: s.conn, reason: "Disconnected".into() });
    s.gone = true;
    Ok(())
}
