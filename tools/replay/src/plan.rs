//! What to replay, read from the vanilla session: the join packets, and per life (spawn →
//! wounded/dead/next spawn/disconnect) its spawn transform and the client packets after its
//! FinishLoading.

use capdiff::names::Names;
use capdiff::session::{Pkt, Session};
use rsf_net::{Direction, Packet};
use rsf_proto::generated::protobuf::Entity;

/// `BasePlayer.PlayerFlags`.
pub const SLEEPING: i32 = 16;
pub const WOUNDED: i32 = 64;
/// `BaseCombatEntity.LifeState.Dead`.
pub const DEAD: i32 = 1;

#[derive(Debug, Clone)]
pub struct Life {
    pub index: usize,
    /// RespawnAt's position and the yaw of EnterGame's ForceViewAnglesTo.
    pub spawn: [f32; 3],
    pub yaw: f32,
    pub finish_loading: f64,
    pub end: f64,
    pub end_reason: &'static str,
    /// A rejoin into a player that died before it disconnected: no RespawnAt, the client is
    /// on its death screen (the `spawn` is where it lies) until it respawns (the next life).
    pub dead: bool,
}

pub struct Plan {
    pub session: Session,
    pub ready: f64,
    /// Indices of the non-tick client packets between Ready and the first FinishLoading.
    pub join: Vec<usize>,
    pub lives: Vec<Life>,
}

pub fn rpc_name(p: &Pkt, names: &Names) -> Option<String> {
    match p.packet(){
        Some(Packet::RpcMessage(r)) => Some(names.get(r.name_id)),
        _ => None,
    }
}

/// The connection's own player: its userid, and the owner-only metabolism (`BasePlayer.Save`) —
/// a dead sleeper left by an earlier session carries the same userid.
pub fn is_own(bp: &rsf_proto::generated::protobuf::BasePlayer, userid: u64) -> bool {
    bp.userid == userid && bp.metabolism.is_some()
}

pub fn own_entity(p: &Pkt, userid: u64) -> Option<&Entity> {
    match p.packet(){
        Some(Packet::Entities(e)) if p.dir == Direction::ServerToClient => e
            .entity
            .base_player
            .as_ref()
            .is_some_and(|bp| is_own(bp, userid))
            .then_some(&e.entity),
        _ => None,
    }
}

/// The own player's health in `life`'s RespawnAt snapshot (`BasePlayer.StartHealth`'s roll).
pub fn spawn_health(plan: &Plan, life: &Life) -> Option<f32> {
    spawn_snapshot(plan, life)?.base_combat.as_ref().map(|c| c.health)
}

/// `[calories, hydration]` in `life`'s RespawnAt snapshot (`MetabolismAttribute.Reset`'s rolls).
pub fn spawn_metabolism(plan: &Plan, life: &Life) -> Option<[f32; 2]> {
    let m = spawn_snapshot(plan, life)?.base_player.as_ref()?.metabolism.as_ref()?;
    Some([m.calories, m.hydration])
}

fn spawn_snapshot<'p>(plan: &'p Plan, life: &Life) -> Option<&'p Entity> {
    let s = &plan.session;
    let own: Vec<&Entity> = s.packets.iter().take_while(|p| p.t <= life.finish_loading).filter_map(|p| own_entity(p, s.userid)).collect();
    own.into_iter().rev().find(|e| state(e).1 != DEAD && state(e).0 & SLEEPING != 0)
}

/// Each own-player snapshot in `[from, to]` (session seconds): `(t, health, playerFlags, lifestate)`.
pub fn own_states(plan: &Plan, from: f64, to: f64) -> Vec<(f64, f32, i32, i32)> {
    let s = &plan.session;
    s.packets
        .iter()
        .filter(|p| p.t >= from && p.t <= to)
        .filter_map(|p| own_entity(p, s.userid).map(|e| (p.t, e)))
        .map(|(t, e)| (t, e.base_combat.as_ref().map_or(0.0, |c| c.health), state(e).0, state(e).1))
        .collect()
}

/// Where the join's player was created, `[x, y, z, yaw]`: its first own snapshot after the Ready
/// when that one is dead (ServerMgr.SpawnNewPlayer's point, or a dead player kept for its
/// KillMessage); a woken sleeper gives `None`.
pub fn new_player_point(plan: &Plan) -> Option<[f32; 4]> {
    let s = &plan.session;
    let e = s.packets.iter().filter(|p| p.t >= plan.ready).find_map(|p| own_entity(p, s.userid))?;
    let b = e.base_entity.as_ref().filter(|_| state(e).1 == DEAD)?;
    Some([b.pos.x, b.pos.y, b.pos.z, b.rot.y])
}

/// The f32 yaw whose `Quaternion.Euler(0, yaw, 0) * forward` is ForceViewAnglesTo's `f` bit for bit, else
/// the nearest: a plain atan2 lands an ulp off and ours re-sends that forward.
fn yaw_of_forward(x: f32, z: f32) -> f32 {
    let guess = (x as f64).atan2(z as f64).to_degrees().rem_euclid(360.0) as f32;
    let exact = |y: f32| {
        let f = rsf_server::entity::player::yaw_forward(y);
        f.x.to_bits() == x.to_bits() && f.z.to_bits() == z.to_bits()
    };
    (0..=64)
        .flat_map(|d: i32| [d, -d])
        .map(|d| f32::from_bits(guess.to_bits().wrapping_add_signed(d)))
        .find(|&y| y.is_finite() && exact(y))
        .unwrap_or(guess)
}

fn state(e: &Entity) -> (i32, i32) {
    let flags = e.base_player.as_ref().map_or(0, |b| b.player_flags);
    let life = e.base_combat.as_ref().map_or(0, |c| c.state);
    (flags, life)
}

pub fn build(session: Session, names: &Names) -> Result<Plan, String> {
    let pk = &session.packets;
    let ready = pk
        .iter()
        .find(|p| matches!(p.packet(), Some(Packet::Ready(_))))
        .map(|p| p.t)
        .ok_or("vanilla session has no Ready")?;
    let fls: Vec<usize> = (0..pk.len())
        .filter(|&i| {
            pk[i].dir == Direction::ServerToClient
                && rpc_name(&pk[i], names).as_deref() == Some("finishloading")
        })
        .collect();
    let first_fl = fls.first().map(|&i| pk[i].t).ok_or("no FinishLoading")?;
    let join = (0..pk.len())
        .filter(|&i| {
            let p = &pk[i];
            p.dir == Direction::ClientToServer
                && p.t > ready
                && p.t < first_fl
                && !matches!(p.packet(), Some(Packet::Tick(_)))
        })
        .collect();
    let mut lives = Vec::new();
    for (n, &fl) in fls.iter().enumerate() {
        let t = pk[fl].t;
        let mut own = pk[..fl].iter().rev().filter_map(|p| own_entity(p, session.userid));
        let dead = own.clone().next().is_some_and(|e| state(e).1 == DEAD);
        let spawn = if dead { own.next() } else { own.find(|e| state(e).1 != DEAD && state(e).0 & SLEEPING != 0) }
            .ok_or_else(|| format!("life {}: no RespawnAt snapshot", n + 1))?;
        let pos = spawn.base_entity.as_ref().map(|b| b.pos.clone()).unwrap_or_default();
        let yaw = pk[fl..]
            .iter()
            .take_while(|p| p.t < t + 0.1)
            .find_map(|p| match p.packet(){
                Some(Packet::RpcMessage(r)) if names.get(r.name_id) == "forceviewanglesto" => {
                    let f = rsf_net::NetReader::new(&r.args).vector3().ok()?;
                    Some(yaw_of_forward(f.x, f.z))
                }
                _ => None,
            })
            .unwrap_or_else(|| spawn.base_entity.as_ref().map_or(0.0, |b| b.rot.y));
        let next = fls.get(n + 1).map(|&i| pk[i].t);
        let mut end = (next.unwrap_or(f64::INFINITY), "next spawn");
        if let Some(p) = pk[fl..].iter().filter(|_| !dead).find(|p| {
            next.is_none_or(|nt| p.t < nt)
                && own_entity(p, session.userid).is_some_and(|e| {
                    let (flags, life) = state(e);
                    life == DEAD || flags & WOUNDED != 0
                })
        }) {
            end = (p.t, "wounded or dead");
        }
        if end.0.is_infinite() {
            end = (pk.last().map_or(t, |p| p.t), "disconnect");
        }
        lives.push(Life {
            index: n + 1,
            spawn: [pos.x, pos.y, pos.z],
            yaw,
            finish_loading: t,
            end: end.0,
            end_reason: end.1,
            dead,
        });
    }
    Ok(Plan {
        session,
        ready,
        join,
        lives,
    })
}

impl Plan {
    /// The first client packet's arrival in the frame whose `Net.sv.Cycle` handled the Ready
    /// (`ready` without frame stamps): before that frame's start, by up to a frame.
    pub fn ready_frame(&self) -> f64 {
        self.ready_packet().and_then(|p| p.frame_t).unwrap_or(self.ready)
    }

    /// `Time.time` of the frame that handled the Ready, in captures with frame stamps.
    pub fn ready_time(&self) -> Option<f32> {
        self.ready_packet()?.frame_time
    }

    fn ready_packet(&self) -> Option<&Pkt> {
        self.session.packets.iter().find(|p| matches!(p.packet(), Some(Packet::Ready(_))))
    }

    /// Client packets of a life after its FinishLoading, up to `until` (session seconds).
    pub fn life_packets(&self, life: &Life, until: Option<f64>) -> Vec<usize> {
        let end = until.map_or(life.end, |u| u.min(life.end));
        (0..self.session.packets.len())
            .filter(|&i| {
                let p = &self.session.packets[i];
                p.dir == Direction::ClientToServer
                    && p.t >= life.finish_loading
                    && p.t < end
                    && !matches!(p.packet(), Some(Packet::DisconnectReason(_)))
            })
            .collect()
    }

    pub fn packet_by_type(&self, f: impl Fn(&Packet) -> bool) -> Option<&Pkt> {
        self.session
            .packets
            .iter()
            .find(|p| p.packet().is_some_and(&f))
    }
}

#[cfg(test)]
mod tests {
    /// combat6-fire-s28: atan2 put the re-sent forward an ulp off vanilla's (x 0x3ee93ef1 vs 0x3ee93ef2).
    #[test]
    fn yaw_reproduces_the_forward_bits() {
        let (x, z) = (f32::from_bits(0x3ee9_3ef2), f32::from_bits(0x3f63_e489));
        let f = rsf_server::entity::player::yaw_forward(super::yaw_of_forward(x, z));
        assert_eq!((f.x.to_bits(), f.z.to_bits()), (x.to_bits(), z.to_bits()));
    }
}
