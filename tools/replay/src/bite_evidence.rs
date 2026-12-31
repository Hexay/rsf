//! What a lone `TakeDamageHit` (a god player's, no `DirectionalDamage`) needs to be an animal's bite.
//!
//! Every animal attack goes through `BaseCombatEntity.OnAttacked(float, …)` or `Hurt(float, …)`, whose
//! `HitInfo.Init` names attacker and type. A capture that probed `HitInfo.Init` holds each bite there
//! (`probe_bites`), so a lone hit is none. Without probes the biter's own montage decides, and a client's
//! `PlayerAttack` / `OnProjectileAttack` on the player takes the hit it caused: the replay sends that packet itself.

use capdiff::names::Names;
use capdiff::session::Pkt;
use rsf_net::{Direction, NetReader, Packet};
use rsf_proto::Limits;
use rsf_proto::generated::protobuf::{PlayerAttack, PlayerProjectileAttack};

use crate::animals::{Animal, BITE, Bite, SAME_FRAME, dist};
use crate::plan::Plan;
use crate::probes::Rec;

/// The entity a client `PlayerAttack` / `OnProjectileAttack` hit.
pub fn hit_id(name: &str, args: &[u8]) -> Option<u64> {
    let r = NetReader::new(args);
    let attack = match name {
        "playerattack" => r.proto::<PlayerAttack>(Limits::rpc()).ok()?.attack,
        "onprojectileattack" => r.proto::<PlayerProjectileAttack>(Limits::rpc()).ok()?.player_attack?.attack,
        _ => None,
    };
    attack.map(|a| a.hit_id.0).filter(|&h| h != 0)
}

#[derive(Debug, Default)]
pub struct Evidence {
    /// The capture probed `HitInfo.Init`.
    pub probed: bool,
    /// Every connection's hits: unix seconds, the entity hit.
    client_hits: Vec<(f64, u64)>,
    /// [`bites`].
    bites: Vec<NotifiedBite>,
    /// Per animal.
    poses: Vec<(u64, Vec<Pose>)>,
}

/// Unix seconds, position.
type Pose = (f64, [f32; 3]);

/// Unix seconds, victim, `HitInfo.Initiator`.
pub type NotifiedBite = (f64, u64, u64);

/// The Bite hits whose `BaseCombatEntity.DoHitNotify` was probed.
pub fn bites(recs: &[Rec]) -> Vec<NotifiedBite> {
    let bite = |r: &Rec| {
        let info = r.v.get("info")?;
        info["damageTypes"].get(BITE)?.as_str().filter(|&a| a != "0x00000000")?;
        Some((r.t, r.ent?, info["Initiator"].as_u64()?))
    };
    recs.iter().filter(|r| r.f == "BaseCombatEntity.DoHitNotify").filter_map(bite).collect()
}

/// A bitten sleeper that is a replayed player goes by its userid, since ours gives it another net id.
pub fn name_sleepers(bites: &mut [Bite], user_of: impl Fn(u64) -> Option<u64>) {
    for b in bites.iter_mut().filter(|b| b.victim != 0 && b.target == b.victim) {
        if let Some(user) = user_of(b.victim) {
            (b.target, b.userid) = (0, user);
        }
    }
}

impl Evidence {
    /// `all`: every connection's packets.
    pub fn new(probed: bool, all: &Plan, names: &Names) -> Self {
        let hit = |p: &Pkt| match p.packet()? {
            Packet::RpcMessage(r) if p.dir == Direction::ClientToServer => Some((all.session.start + p.t, hit_id(&names.get(r.name_id), &r.args)?)),
            _ => None,
        };
        Self { probed, client_hits: all.session.packets.iter().filter_map(hit).collect(), ..Self::default() }
    }

    pub fn with_bites(mut self, bites: Vec<NotifiedBite>) -> Self {
        self.bites = bites;
        self
    }

    /// Every connection's animal poses: `all` on the clock whose zero is `origin` (unix seconds).
    pub fn with_poses(mut self, origin: f64, all: &[Animal]) -> Self {
        let poses = |a: &Animal| a.start.iter().chain(&a.track).map(|s| (origin + s.t, s.pos)).collect();
        self.poses = all.iter().map(|a| (a.uid, poses(a))).collect();
        self
    }

    /// The animal nearest `p` within `range` at `t` (unix seconds) by its last pose sent to anyone: a joining player is
    /// bitten before its own queue sends it the biter (clocks3-loot-w8: 2 s).
    pub fn animal_at(&self, t: f64, p: [f32; 3], range: f32) -> Option<u64> {
        let last = |poses: &[Pose]| poses.iter().rev().find(|s| s.0 <= t).map(|s| dist(s.1, p));
        let near = self.poses.iter().filter_map(|(uid, poses)| Some((last(poses)?, *uid))).filter(|n| n.0 <= range);
        near.min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))).map(|n| n.1)
    }

    /// The recorded biter of the `TakeDamageHit` on `victim` at `t` (unix seconds).
    pub fn biter(&self, victim: Option<u64>, t: f64) -> Option<u64> {
        self.bites.iter().find(|b| Some(b.1) == victim && (0.0..=SAME_FRAME).contains(&(t - b.0))).map(|b| b.2)
    }

    /// The hits on `victim`, on the clock that starts at `start`.
    pub fn on(&self, victim: Option<u64>, start: f64) -> ClientHits {
        ClientHits(self.client_hits.iter().filter(|h| Some(h.1) == victim).map(|h| h.0 - start).collect())
    }
}

/// The player's own `TakeDamageHit`s, numbered from 1 in wire order, and those followed by an impact on the player.
///
/// `Effect.server.ImpactEffect` has no animal caller (`State_AnimalBite`, `State_Attack`: `OnAttacked` alone); every
/// caller with a struck player runs it after that hit's `OnAttacked`: a trigger (`TriggerHurtNotChild`), a turret, a
/// melee weapon. So the impact's origin says nothing here (a trigger's is `InverseTransformPoint(position + up)`,
/// which rounds off (0, 1, 0)).
#[derive(Default)]
pub struct OwnHits {
    count: usize,
    last: f64,
    impacted: std::collections::HashSet<usize>,
}

impl OwnHits {
    /// A `TakeDamageHit` at `t`: its number.
    pub fn hit(&mut self, t: f64) -> usize {
        self.count += 1;
        self.last = t;
        self.count
    }

    /// The number of the `TakeDamageHit` a `DirectionalDamage` seen now belongs to: `Hurt` sends it first.
    pub fn next(&self) -> usize {
        self.count + 1
    }

    /// An impact effect on the player at `t`: the hit just before it in that frame is no animal's.
    pub fn impact(&mut self, t: f64) {
        if self.count > 0 && t - self.last <= SAME_FRAME {
            self.impacted.insert(self.count);
        }
    }

    pub fn impacted(&self, number: usize) -> bool {
        self.impacted.contains(&number)
    }
}

/// One player's client hits not yet matched to a `TakeDamageHit`.
pub struct ClientHits(Vec<f64>);

impl ClientHits {
    /// Whether a client's hit caused the `TakeDamageHit` at `t`; each causes one.
    pub fn take(&mut self, t: f64) -> bool {
        let hit = self.0.iter().position(|&h| (0.0..=SAME_FRAME).contains(&(t - h)));
        hit.map(|i| self.0.remove(i)).is_some()
    }
}
