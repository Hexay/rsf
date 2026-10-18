//! Gather actions for tests and parity sessions: teleport (admin console), look, swing the held
//! rock at an entity (`PlayerAttack`), pick up a collectible (`Pickup`), and the scripted session
//! that does hemp → tree → ore. Hit points are taken a fixed reach along the eye ray, in front of
//! the target (no client colliders): the same claim on every server.

use std::time::Duration;

use rsf_net::{ConsoleCommandC2S, Payload, RpcMessage, Vector3};
use rsf_proto::Message;
use rsf_proto::generated::global::NetworkableId;
use rsf_proto::generated::protobuf::{Attack, PlayerAttack};
use rsf_raknet::Priority;
use tracing::{info, warn};

use crate::client::Client;
use crate::dispatch::RELIABLE;
use crate::error::{ClientError, Result};
use crate::inventory::BELT;
use crate::movement::{EYE_HEIGHT, buttons};

pub mod ids {
    pub const PLAYER_ATTACK: u32 = 4_088_326_849;
    pub const PICKUP: u32 = 2_778_075_470;
    /// `assets/bundled/prefabs/autospawn/collectable/hemp/hemp-collectable.prefab`.
    pub const HEMP_COLLECTABLE: u32 = 3_006_540_952;
    /// `StringPool.Get("wood")` / `("rock")`: hit materials.
    pub const WOOD: u32 = 3_642_589_474;
    pub const ROCK: u32 = 2_486_181_786;
}

/// `note.inv "itemid" "amount" "name" "reason"` → (itemid, amount).
pub fn parse_note(line: &str) -> Option<(i32, i32)> {
    let rest = line.strip_prefix("note.inv")?;
    let mut parts = rest.split('"').skip(1).step_by(2);
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

/// What the session targets: a teleport to start from, the saved uids of a tree and an ore
/// (the same on every server restoring the same `.sav`), swings at each.
#[derive(Debug, Clone, Default)]
pub struct GatherPlan {
    pub start: Option<Vector3>,
    pub tree: Option<u64>,
    pub ore: Option<u64>,
    pub swings: u32,
    /// How long to wait for a hemp plant to be in view (spawn populations tick every 60 s).
    pub hemp_wait: Duration,
}

fn sub(a: &Vector3, b: &Vector3) -> Vector3 {
    Vector3 {
        x: a.x - b.x,
        y: a.y - b.y,
        z: a.z - b.z,
    }
}

fn len(v: &Vector3) -> f32 {
    (v.x * v.x + v.y * v.y + v.z * v.z).sqrt()
}

impl Client {
    fn rpc_entity(&mut self, entity: u64, name_id: u32, args: Vec<u8>) -> Result<()> {
        let packet = RpcMessage {
            entity,
            name_id,
            args,
        }
        .encode()?;
        self.conn.send_raw(packet, RELIABLE, Priority::Normal)?;
        Ok(())
    }

    /// A client console command (e.g. `global.teleportpos x,y,z` as an admin).
    pub fn console(&mut self, line: &str) -> Result<()> {
        info!(line, "console");
        let packet = ConsoleCommandC2S(line.to_owned()).encode()?;
        self.conn.send_raw(packet, RELIABLE, Priority::Normal)?;
        Ok(())
    }

    /// `global.teleportpos`; the server answers with ForcePositionTo, which moves the mover.
    pub async fn teleport(&mut self, to: &Vector3) -> Result<()> {
        let seen = self.report.corrections;
        self.console(&format!("global.teleportpos {},{},{}", to.x, to.y, to.z))?;
        let mut waited = 0u64;
        self.drive(|c, n| {
            waited = n;
            (c.report.corrections == seen && n < 96).then_some((0, 0.0))
        })
        .await?;
        if self.report.corrections == seen {
            warn!(
                ?to,
                waited, "no ForcePosition after teleportpos (not an admin?)"
            );
        }
        self.idle(Duration::from_millis(500)).await
    }

    /// The held entity of the first belt item (the rock).
    fn held_rock(&self) -> Option<u64> {
        let belt = self.inventory.containers[BELT].as_ref()?;
        belt.contents
            .first()
            .map(|i| i.held_entity.0)
            .filter(|h| *h != 0)
    }

    /// One swing: FIRE_PRIMARY, then `PlayerAttack` with a hit `reach` m along the eye ray.
    pub async fn swing(
        &mut self,
        target: u64,
        aim: &Vector3,
        reach: f32,
        material: u32,
    ) -> Result<()> {
        let held = self
            .held_rock()
            .ok_or(ClientError::Protocol("no held rock".into()))?;
        let mover = self
            .mover
            .as_mut()
            .ok_or(ClientError::Protocol("not spawned".into()))?;
        mover.look_at(aim);
        let eye = Vector3 {
            y: mover.pos.y + EYE_HEIGHT,
            ..mover.pos.clone()
        };
        let d = mover.look();
        let hit = Vector3 {
            x: eye.x + d.x * reach,
            y: eye.y + d.y * reach,
            z: eye.z + d.z * reach,
        };
        let origin = self
            .cache
            .get(target)
            .map(|e| e.pos.clone())
            .unwrap_or_default();
        let normal = Vector3 {
            x: -d.x,
            y: -d.y,
            z: -d.z,
        };
        self.drive(|_, n| (n < 2).then_some((if n == 0 { buttons::FIRE_PRIMARY } else { 0 }, 0.0)))
            .await?;
        let attack = PlayerAttack {
            attack: Some(Box::new(Attack {
                point_start: eye,
                point_end: hit.clone(),
                hit_id: NetworkableId(target),
                hit_position_local: sub(&hit, &origin),
                hit_position_world: hit,
                hit_normal_local: normal.clone(),
                hit_normal_world: normal,
                hit_material_id: material,
                ..Default::default()
            })),
            projectile_id: 0,
        };
        info!(target, "PlayerAttack");
        let args = attack
            .to_bytes()
            .map_err(|e| ClientError::Protocol(format!("encoding PlayerAttack: {e}")))?;
        self.rpc_entity(held, ids::PLAYER_ATTACK, args)
    }

    /// `Pickup` on a collectible or dropped item.
    pub fn pickup(&mut self, entity: u64) -> Result<()> {
        info!(entity, "Pickup");
        self.rpc_entity(entity, ids::PICKUP, Vec::new())
    }

    fn nearest(&self, prefab: u32) -> Option<(u64, Vector3)> {
        let own = self.mover.as_ref()?.pos.clone();
        self.cache
            .iter()
            .filter(|e| e.prefab_id == prefab)
            .map(|e| (e.id, e.pos.clone()))
            .min_by(|a, b| len(&sub(&a.1, &own)).total_cmp(&len(&sub(&b.1, &own))))
    }

    /// Teleports `stand` m short of `target` on the line from where we are, at terrain height
    /// (`height`, else the target's).
    async fn approach(
        &mut self,
        target: &Vector3,
        stand: f32,
        height: &dyn Fn(f32, f32) -> Option<f32>,
    ) -> Result<()> {
        let own = self
            .mover
            .as_ref()
            .map(|m| m.pos.clone())
            .unwrap_or_default();
        let mut d = sub(&own, target);
        d.y = 0.0;
        let l = len(&d).max(1e-3);
        let (x, z) = (target.x + d.x / l * stand, target.z + d.z / l * stand);
        let y = height(x, z).unwrap_or(target.y);
        self.teleport(&Vector3 { x, y, z }).await
    }

    /// The scripted gather session: hold the rock, pick the nearest hemp, swing at the tree,
    /// then at the ore; every `note.inv` lands in the report.
    pub async fn gather_session(
        &mut self,
        plan: &GatherPlan,
        height: &dyn Fn(f32, f32) -> Option<f32>,
    ) -> Result<()> {
        let rock = self
            .inventory
            .items(BELT)
            .first()
            .map(|i| i.0)
            .ok_or(ClientError::Protocol("no rock".into()))?;
        if let Some(m) = self.mover.as_mut() {
            m.active_item = rock;
        }
        if let Some(at) = &plan.start {
            let y = height(at.x, at.z).unwrap_or(at.y);
            self.teleport(&Vector3 { y, ..at.clone() }).await?;
        }
        let ticks =
            plan.hemp_wait.as_millis() as u64 / crate::movement::TICK_INTERVAL.as_millis() as u64;
        self.drive(|c, n| {
            (c.nearest(ids::HEMP_COLLECTABLE).is_none() && n < ticks).then_some((0, 0.0))
        })
        .await?;
        match self.nearest(ids::HEMP_COLLECTABLE) {
            Some((id, pos)) => {
                self.approach(&pos, 1.0, height).await?;
                self.pickup(id)?;
                self.idle(Duration::from_secs(1)).await?;
            }
            None => warn!("no hemp in view"),
        }
        for (uid, stand, lift, material) in [
            (plan.tree, 1.5, EYE_HEIGHT, ids::WOOD),
            (plan.ore, 2.0, 0.5, ids::ROCK),
        ] {
            let Some(uid) = uid else { continue };
            let Some(pos) = self.cache.get(uid).map(|e| e.pos.clone()) else {
                warn!(uid, "target not in view");
                continue;
            };
            self.approach(&pos, stand, height).await?;
            let foot = self.mover.as_ref().map_or(pos.y, |m| m.pos.y);
            let aim = Vector3 {
                y: if lift == EYE_HEIGHT {
                    foot + EYE_HEIGHT
                } else {
                    pos.y + lift
                },
                ..pos.clone()
            };
            self.idle(Duration::from_millis(1500)).await?;
            for _ in 0..plan.swings {
                self.swing(uid, &aim, 0.7, material).await?;
                self.idle(Duration::from_millis(1500)).await?;
            }
        }
        Ok(())
    }
}
