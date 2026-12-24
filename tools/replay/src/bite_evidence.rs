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

use crate::animals::SAME_FRAME;
use crate::plan::Plan;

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
}

impl Evidence {
    /// `all`: every connection's packets.
    pub fn new(probed: bool, all: &Plan, names: &Names) -> Self {
        let hit = |p: &Pkt| match p.packet()? {
            Packet::RpcMessage(r) if p.dir == Direction::ClientToServer => Some((all.session.start + p.t, hit_id(&names.get(r.name_id), &r.args)?)),
            _ => None,
        };
        Self { probed, client_hits: all.session.packets.iter().filter_map(hit).collect() }
    }

    /// The hits on `victim`, on the clock that starts at `start`.
    pub fn on(&self, victim: Option<u64>, start: f64) -> ClientHits {
        ClientHits(self.client_hits.iter().filter(|h| Some(h.1) == victim).map(|h| h.0 - start).collect())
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
