//! The replaying client, independent of transport and clock: answers the handshake with vanilla's
//! own GiveUserInformation and Ready, schedules the life's client packets (and server-console
//! injects) on vanilla's timeline anchored at our Ready and our FinishLoading, and rewrites ids
//! from what each side has revealed. Times are seconds on the driver's clock.

use capdiff::names::Names;
use rsf_net::{ConsoleCommandC2S, Direction, GiveUserInformation, PROTOCOL, Packet, Payload};

use crate::inject::Inject;
use crate::plan::{Life, Plan};
use crate::rewrite::{Ctx, Rewriter};
use crate::view::View;

/// Responses still collected after the last replayed packet, seconds.
pub const LINGER: f64 = 3.0;
pub const JOIN_TIMEOUT: f64 = 90.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Ready,
    FinishLoading,
}

#[derive(Debug, Clone, Copy)]
pub enum Item {
    Packet(usize),
    Inject(usize),
}

/// One replayed client packet: vanilla's index and our send time (unix seconds).
#[derive(Debug, Clone)]
pub struct Sent {
    pub index: usize,
    pub at: f64,
}

pub struct Outcome {
    pub sent: Vec<Sent>,
    pub kicked: Option<String>,
    pub remap: crate::remap::Remap,
    pub errors: Vec<String>,
}

pub struct Client<'a> {
    plan: &'a Plan,
    names: &'a Names,
    van: View,
    ours: View,
    rw: Rewriter,
    /// Next vanilla packet index not yet fed to the vanilla view / tick baseline.
    cursor: usize,
    pub ready_at: Option<f64>,
    pub fl_at: Option<f64>,
    pub out: Outcome,
    /// Life packets run on a clock shared with other clients (several sessions replayed
    /// together): `Pending` until it is known, else its (our time, vanilla unix time) pair.
    pub shared: Clock,
    /// The join's packets go out back to back after our Ready (a player already in game when
    /// the replayed window opens).
    pub compress_join: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Clock {
    /// Anchored at our own FinishLoading.
    Own,
    Pending,
    At(f64, f64),
}

/// Join packets after our Ready, then the life's packets and injects in vanilla time order. A
/// packet is due at its vanilla frame's start when the capture has frames: one frame's packets
/// reach one sim step (docs/net/replay/SESSIONS.md § Several sessions (One step per vanilla frame)).
pub fn queue(plan: &Plan, life: &Life, until: Option<f64>, injects: &[Inject]) -> Vec<(Item, f64, Anchor)> {
    let at = |i: usize| plan.session.packets[i].frame_t.unwrap_or(plan.session.packets[i].t);
    let mut life_items: Vec<(Item, f64)> = plan
        .life_packets(life, until)
        .into_iter()
        .map(|i| (Item::Packet(i), at(i)))
        .chain(
            injects
                .iter()
                .enumerate()
                .filter(|(_, j)| until.is_none_or(|u| j.t - life.finish_loading <= u))
                .map(|(k, j)| (Item::Inject(k), j.t)),
        )
        .collect();
    life_items.sort_by(|a, b| a.1.total_cmp(&b.1));
    plan.join
        .iter()
        .map(|&i| (Item::Packet(i), at(i), Anchor::Ready))
        .chain(life_items.into_iter().map(|(it, t)| (it, t, Anchor::FinishLoading)))
        .collect()
}

impl<'a> Client<'a> {
    pub fn new(plan: &'a Plan, names: &'a Names) -> Self {
        let userid = plan.session.userid;
        Self {
            plan,
            names,
            van: View::new(userid),
            ours: View::new(userid),
            rw: Rewriter::default(),
            cursor: 0,
            ready_at: None,
            fl_at: None,
            out: Outcome { sent: Vec::new(), kicked: None, remap: Default::default(), errors: Vec::new() },
            shared: Clock::Own,
            compress_join: false,
        }
    }

    /// Ids above `floor` are window-created (`Remap::fresh_above`).
    pub fn fresh_above(&mut self, floor: u64) {
        self.rw.remap.fresh_above = Some(floor);
    }

    /// When vanilla packet time `t` is due on our clock; `None` until its anchor is known.
    pub fn due(&self, t: f64, a: Anchor, life: &Life) -> Option<f64> {
        let (anchor, base) = match a {
            Anchor::Ready if self.compress_join => (self.ready_at.filter(|_| self.ours.own.is_some())?, t),
            Anchor::Ready => (self.ready_at.filter(|_| self.ours.own.is_some())?, self.plan.ready),
            Anchor::FinishLoading => match self.shared {
                Clock::Own => (self.fl_at?, life.finish_loading),
                Clock::Pending => return None,
                Clock::At(ours, van) => {
                    return Some((ours + (self.plan.session.start + t - van)).max(self.fl_at?));
                }
            },
        };
        Some(anchor + (t - base).max(0.0))
    }

    /// Takes one packet from our server at `now`; returns a handshake reply to send.
    pub fn on_packet(&mut self, b: &[u8], now: f64) -> Result<Option<Vec<u8>>, String> {
        let Ok(p) = Packet::decode(Direction::ServerToClient, b) else {
            return Ok(None);
        };
        self.ours.feed(&p, self.names);
        Ok(match &p {
            Packet::RequestUserInformation(_) => Some(self.first(|p| matches!(p, Packet::GiveUserInformation(_)))?),
            Packet::Approved(_) => {
                self.ready_at = Some(now);
                Some(self.first(|p| matches!(p, Packet::Ready(_)))?)
            }
            Packet::RpcMessage(r) if Some(r.entity) == self.ours.own && self.names.get(r.name_id) == "finishloading" => {
                self.fl_at.get_or_insert(now);
                None
            }
            Packet::DisconnectReason(r) => {
                self.out.kicked = Some(r.0.clone());
                None
            }
            _ => None,
        })
    }

    fn first(&self, f: impl Fn(&Packet) -> bool) -> Result<Vec<u8>, String> {
        let p = self.plan.packet_by_type(f).ok_or("vanilla handshake packet missing")?;
        match p.packet(){
            Some(Packet::GiveUserInformation(u)) => with_our_protocol(u),
            _ => Ok(p.raw.clone()),
        }
    }

    /// The bytes to send for queue item `it`, recorded as sent at unix time `at` if it is an action.
    pub fn bytes(&mut self, it: Item, injects: &[Inject], at: f64) -> Option<Vec<u8>> {
        match it {
            Item::Packet(i) => self.rewrite(i, at),
            Item::Inject(k) => match ConsoleCommandC2S(injects[k].command.clone()).encode() {
                Ok(raw) => Some(raw),
                Err(e) => {
                    self.out.errors.push(format!("inject {:?}: {e}", injects[k].command));
                    None
                }
            },
        }
    }

    /// Feeds vanilla's stream up to packet `i`, then rewrites `i`.
    fn rewrite(&mut self, i: usize, at: f64) -> Option<Vec<u8>> {
        let pk = &self.plan.session.packets;
        while self.cursor < i {
            let p = &pk[self.cursor];
            match (p.packet(), p.dir) {
                (Some(Packet::Tick(body)), Direction::ClientToServer) => self.rw.skip_tick(body),
                (Some(q), Direction::ServerToClient) => {
                    if let Packet::EntityDestroy(d) = q {
                        self.rw.remap.settle(d.id, &self.van, &self.ours);
                    }
                    self.van.feed(q, self.names)
                }
                _ => {}
            }
            self.cursor += 1;
        }
        self.cursor = i + 1;
        let p = &pk[i];
        let cx = Ctx { van: &self.van, ours: &self.ours, names: self.names };
        match self.rw.rewrite(&p.raw, p.packet(), &cx) {
            Ok(raw) => {
                self.out.sent.push(Sent { index: i, at });
                Some(raw)
            }
            Err(e) => {
                self.out.errors.push(format!("#{i} {}: {e}", p.label));
                None
            }
        }
    }

    /// The vanilla entity id an `entid` console line or an RPC in queue item `it` targets, when
    /// this client can not map it itself (`remote_ids`).
    pub fn unmapped_target(&self, it: Item) -> Option<u64> {
        let Item::Packet(i) = it else { return None };
        let id = match self.plan.session.packets[i].packet() {
            Some(Packet::ConsoleCommandC2S(c)) => crate::rewrite::entid_target(&c.0)?,
            Some(Packet::RpcMessage(m)) if m.entity != 0 => m.entity,
            _ => return None,
        };
        let known = self.van.ents.contains_key(&id) || self.rw.remap.map.contains_key(&id);
        (!known && self.spawned_as(id).is_none()).then_some(id)
    }

    /// Ours' id for an entity this client spawned with `entity.spawn` (vanilla id `id`).
    pub fn spawned_as(&self, id: u64) -> Option<u64> {
        self.ours.same_spawn(&self.van, id)
    }

    pub fn vanilla_entity(&self, id: u64) -> Option<&crate::view::Ent> {
        self.van.ents.get(&id)
    }

    /// A vanilla → ours id found outside this client's views.
    pub fn learn(&mut self, vanilla: u64, ours: u64) {
        self.rw.remap.map.insert(vanilla, ours);
    }

    /// Vanilla's stream fed on to session second `end`, then every id the two views pair
    /// (`Remap::paired`).
    pub fn id_pairs(&mut self, end: f64) -> crate::idmap::IdPairs {
        for p in self.plan.session.packets[self.cursor..].iter().take_while(|p| p.t <= end) {
            if let (Some(q), Direction::ServerToClient) = (p.packet(), p.dir) {
                self.van.feed(q, self.names);
            }
            self.cursor += 1;
        }
        self.rw.remap.paired(&self.van, &self.ours)
    }

    pub fn finish(mut self) -> Outcome {
        // settle is first-come: walk ascending (vanilla's allocation order, as Remap::paired), never HashMap order
        let mut ids: Vec<u64> = self.van.ents.keys().copied().collect();
        ids.sort_unstable();
        for v in ids {
            self.rw.remap.settle(v, &self.van, &self.ours);
        }
        self.out.remap = std::mem::take(&mut self.rw.remap);
        self.out
    }
}

/// Vanilla's GiveUserInformation with our network protocol, so a session recorded on another
/// build (2634 before 26139947) still joins; everything else is vanilla's bytes.
fn with_our_protocol(u: &GiveUserInformation) -> Result<Vec<u8>, String> {
    GiveUserInformation { protocol: PROTOCOL, ..u.clone() }
        .encode()
        .map_err(|e| e.to_string())
}
