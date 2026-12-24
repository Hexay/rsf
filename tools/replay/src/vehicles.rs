//! rsf.pins `vehicle_collisions` and `mounts` (rsf_server::vehicle::pins): what vanilla's vehicle
//! rigidbodies and dismount-point checks decided, which the server has no physics or transforms
//! for — docs/server/VEHICLES.md.

use std::collections::{BTreeMap, HashMap};

use capdiff::names::Names;
use rsf_net::{Direction, Packet};
use serde::Serialize;

use crate::group::Group;
use crate::plan::{Life, Plan, own_entity};

/// A collision effect a vehicle's physics played (`BaseVehicle.TryShowCollisionFX` and the like):
/// pins'-clock seconds, the effect, where.
#[derive(Debug, Serialize)]
pub struct Collision {
    pub t: f64,
    pub name: String,
    pub pos: [f32; 3],
    pub normal: [f32; 3],
}

/// World-position effects of vehicle physics: collisions, crash debris, wheel impacts.
fn is_physics_fx(name: &str) -> bool {
    name.starts_with("assets/content/vehicles/")
        && ["collision", "debris_effect", "wheel-impact"].iter().any(|k| name.contains(k))
}

/// Each unattached vehicle physics effect vanilla sent in the life.
pub fn collisions(plan: &Plan, life: &Life, names: &Names) -> Vec<Collision> {
    let server = plan.session.packets.iter().filter(|p| p.dir == Direction::ServerToClient);
    server
        .filter(|p| p.t >= life.finish_loading && p.t < life.end)
        .filter_map(|p| match p.packet(){
            Some(Packet::Effect(e)) if e.0.entity.0 == 0 => {
                let name = names.get(e.0.pooledstringid);
                let v = |v: &rsf_proto::generated::unityengine::Vector3| [v.x, v.y, v.z];
                is_physics_fx(&name).then(|| Collision {
                    t: p.t - life.finish_loading,
                    name: name.to_string(),
                    pos: v(&e.0.origin),
                    normal: v(&e.0.normal),
                })
            }
            _ => None,
        })
        .collect()
}

/// A change of the player's `basePlayer.mounted`: pins'-clock seconds, mounted or not, the
/// player's position in that snapshot (the mount anchor or the dismount point), the seat's prefab.
#[derive(Debug, Serialize)]
pub struct MountPin {
    pub t: f64,
    pub mounted: bool,
    pub pos: [f32; 3],
    pub seat_prefab: u32,
    /// The dismount killed the player (`rsf_server::vehicle::pins::MountPin::dies`).
    pub dies: bool,
    /// The snapshot's parent prefab, 0 = none (`rsf_server::vehicle::pins::MountPin::parent_prefab`).
    pub parent_prefab: u32,
    /// `Time.time` of the frame that handled the last client packet before the change
    /// (`rsf_server::vehicle::pins::MountPin::after`); `None` without one or without frame stamps.
    pub after: Option<f32>,
    /// A rider's mount: when the `RPC_WantsMount` came that dismounted it from its old seat and mounted it on this
    /// one (`rsf_server::vehicle::pins::MountPin::changes_seat`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changes_seat: Option<f64>,
}

/// A `TriggerPlayerForce` push (`ApplyInheritedVelocity` → `SetInheritedVelocity`): pins'-clock
/// seconds and the RPC's arguments (hex).
#[derive(Debug, Serialize)]
pub struct Push {
    pub t: f64,
    pub args: String,
}

/// Per userid, every `SetInheritedVelocity` vanilla sent the player: a vehicle's push-out trigger
/// overlapping its capsule, which is physics.
pub fn pushes(g: &Group, names: &Names) -> BTreeMap<String, Vec<Push>> {
    let mut out: BTreeMap<String, Vec<Push>> = BTreeMap::new();
    for m in &g.members {
        let s = &m.plan.session;
        for p in s.packets.iter().filter(|p| p.dir == Direction::ServerToClient) {
            let Some(Packet::RpcMessage(r)) = p.packet()else { continue };
            if p.t < m.life.finish_loading || p.t > m.life.end || names.get(r.name_id) != "setinheritedvelocity" {
                continue;
            }
            let args = r.args.iter().map(|b| format!("{b:02x}")).collect();
            out.entry(s.userid.to_string()).or_default().push(Push { t: m.unix(p.t) - g.origin(), args });
        }
    }
    for v in out.values_mut() {
        v.sort_by(|a, b| a.t.total_cmp(&b.t));
    }
    out
}

/// `DismountPlayer`'s invalid-point branch hurts the player to death in the dismount's frame: an
/// own snapshot dead within `DIES_WITHIN` of packet `i`.
const DIES_WITHIN: f64 = 0.25;

fn dies_after(s: &capdiff::session::Session, i: usize) -> bool {
    let t = s.packets[i].t;
    s.packets[i..]
        .iter()
        .take_while(|p| p.t <= t + DIES_WITHIN)
        .filter_map(|p| own_entity(p, s.userid))
        .any(|e| e.base_combat.as_ref().is_some_and(|c| c.state == crate::plan::DEAD))
}

/// Per userid, every mount and dismount vanilla accepted in the window, in order.
pub fn mounts(g: &Group, names: &Names) -> BTreeMap<String, Vec<MountPin>> {
    let mut out: BTreeMap<String, Vec<MountPin>> = BTreeMap::new();
    for m in &g.members {
        let s = &m.plan.session;
        let mut prefab: HashMap<u64, u32> = HashMap::new();
        let mut last = 0u64;
        let mut handled: Option<f32> = None;
        // The last client packet's time when it is an `RPC_WantsMount`, and the one the last dismount came from.
        let (mut request, mut left_by): (Option<f64>, Option<f64>) = (None, None);
        for (i, p) in s.packets.iter().enumerate() {
            if p.dir == Direction::ClientToServer {
                handled = p.frame_time;
                request = matches!(p.packet(), Some(Packet::RpcMessage(r)) if names.get(r.name_id) == "rpc_wantsmount").then_some(p.t);
            }
            if let (Some(Packet::Entities(e)), Direction::ServerToClient) = (p.packet(), p.dir)
                && let Some(n) = &e.entity.base_networkable
            {
                prefab.insert(n.uid.0, n.prefab_id);
            }
            let Some(e) = own_entity(p, s.userid) else { continue };
            let mounted = e.base_player.as_ref().map_or(0, |b| b.mounted.0);
            if mounted == last {
                continue;
            }
            let seat = if mounted != 0 { mounted } else { last };
            last = mounted;
            let asked = request.filter(|_| mounted != 0 && left_by == request);
            left_by = request.filter(|_| mounted == 0);
            if p.t < m.life.finish_loading || p.t > m.life.end {
                continue;
            }
            let pos = e.base_entity.as_ref().map_or([0.0; 3], |b| [b.pos.x, b.pos.y, b.pos.z]);
            out.entry(s.userid.to_string()).or_default().push(MountPin {
                t: m.unix(p.t) - g.origin(),
                mounted: mounted != 0,
                pos,
                seat_prefab: prefab.get(&seat).copied().unwrap_or(0),
                dies: mounted == 0 && dies_after(s, i),
                parent_prefab: e.parent.as_ref().and_then(|p| prefab.get(&p.uid.0)).copied().unwrap_or(0),
                after: handled,
                changes_seat: asked.map(|t| m.unix(t) - g.origin()),
            });
        }
    }
    for v in out.values_mut() {
        v.sort_by(|a, b| a.t.total_cmp(&b.t));
    }
    out
}
