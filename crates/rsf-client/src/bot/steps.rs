//! Steps the templates share: get an item, put it in the hand, place a deployable on the
//! ground, find what appeared. Each wire message goes through [`Bot::intent`], so it is logged.

use rsf_net::Vector3;
use rsf_proto::Message;
use rsf_proto::generated::protobuf::CreateBuilding;
use rsf_proto::generated::unityengine::{Ray, Vector3 as PVec3};
use serde_json::json;

use super::agent::Bot;
use super::observe::Outcome;
use super::view::{Held, Near, View};
use crate::action::Action;
use crate::error::Result;
use crate::inventory::BELT;
use crate::movement::EYE_HEIGHT;

/// Item ids (truth items.json, build 26139947).
pub mod item {
    pub const HAMMER: i32 = 200_773_292;
    pub const HATCHET: i32 = -1_252_059_217;
    pub const SPEAR: i32 = 1_540_934_679;
    pub const BANDAGE: i32 = -2_072_273_936;
    pub const SYRINGE: i32 = 1_079_279_582;
    pub const BOX: i32 = -180_129_657;
    pub const CODE_LOCK: i32 = 1_159_991_980;
    pub const CAMPFIRE: i32 = 1_946_219_319;
    pub const WOOD: i32 = -151_838_493;
    pub const BUILDING_PLAN: i32 = 1_525_520_776;
    pub const STONES: i32 = -2_099_697_608;
    pub const CLOTH: i32 = -858_312_878;
    pub const REVOLVER: i32 = 649_912_614;
    pub const PISTOL_AMMO: i32 = 785_728_077;
    pub const STONE_HATCHET: i32 = -1_583_967_946;
}

/// Deployed prefab ids.
pub mod prefab {
    pub const WOODBOX: u32 = 1_560_881_570;
    pub const FOUNDATION: u32 = 72_949_757;
    pub const CODE_LOCK: u32 = 3_518_824_735;
}

pub fn v3(v: &Vector3) -> PVec3 {
    PVec3 { x: v.x, y: v.y, z: v.z }
}

/// Inverse of a yaw-`ry`° Unity rotation applied to a direction.
fn local_dir(ry: f32, d: &Vector3) -> Vector3 {
    let (s, c) = ry.to_radians().sin_cos();
    Vector3 { x: d.x * c - d.z * s, y: d.y, z: d.x * s + d.z * c }
}

fn local_point(origin: &Vector3, ry: f32, p: &Vector3) -> Vector3 {
    local_dir(ry, &Vector3 { x: p.x - origin.x, y: p.y - origin.y, z: p.z - origin.z })
}

pub fn eye(v: &View) -> Vector3 {
    Vector3 { y: v.pos.y + EYE_HEIGHT, ..v.pos.clone() }
}

impl Bot {
    /// Our stack of `itemid`, given with admin `inventory.giveid` when we have none.
    pub async fn ensure_item(&mut self, itemid: i32, amount: i32) -> Result<Option<Held>> {
        if let Some(h) = self.view().item(itemid) {
            return Ok(Some(h));
        }
        let line = format!("inventory.giveid {itemid} {amount}");
        self.intent("setup", "inventory.giveid", json!([itemid, amount]), 0, 700, |c| c.console(&line))
            .await?;
        Ok(self.view().item(itemid))
    }

    /// Puts `itemid` in a belt slot and makes it the active item; returns it with its held
    /// entity (after the 1.2 s deploy cooldown vanilla's guns and planners wait out).
    pub async fn wield(&mut self, itemid: i32, amount: i32) -> Result<Option<Held>> {
        let Some(mut h) = self.ensure_item(itemid, amount).await? else {
            return Ok(None);
        };
        if h.container != BELT {
            let v = self.view();
            // A full belt: MoveItem onto the last slot swaps its item out to where ours was.
            let slot = v.belt_free_slot().unwrap_or(5);
            let (uid, belt) = (h.uid, v.belt_uid);
            let args = json!([uid, belt, slot, 0, 0]);
            self.intent("rpc", "PlayerInventory.MoveItem", args, v.own_id, 600, |c| {
                c.act(Action::MoveItem { item: uid, container: belt, slot, amount: 0 })
            })
            .await?;
            match self.view().items.iter().find(|i| i.uid == uid) {
                Some(n) => h = *n,
                None => return Ok(None),
            }
        }
        if self.view().active_item != h.uid {
            self.client()?.act(Action::Hold(h.uid))?;
            self.idle(1200).await?;
        }
        Ok(self.view().items.iter().find(|i| i.uid == h.uid).copied())
    }

    pub async fn holster(&mut self) -> Result<()> {
        self.client()?.act(Action::Hold(0))?;
        self.idle(150).await
    }

    /// A ground point `ahead` m from us in a random direction with no entity within 2 m (deploy
    /// volumes overlap bushes and boxes: "error_notenoughspace"), on the terrain when a map is
    /// loaded.
    pub fn ground_ahead(&mut self, ahead: f32) -> Vector3 {
        let v = self.view();
        let mut at = (v.pos.x, v.pos.z + ahead);
        for _ in 0..12 {
            let yaw = self.rng.range_f32(0.0, 360.0).to_radians();
            at = (v.pos.x + yaw.sin() * ahead, v.pos.z + yaw.cos() * ahead);
            let clear = v
                .near
                .iter()
                .filter(|n| n.parent == 0)
                .all(|n| (n.pos.x - at.0).hypot(n.pos.z - at.1) > 2.0);
            if clear {
                break;
            }
        }
        let (x, z) = at;
        // Gotcha: 2 cm over the heightmap; 0 overlaps the terrain ("error_notenoughspace") and
        // 5 cm floats ("error_notstable").
        let y = self.sh.ground(x, z).unwrap_or(v.pos.y) + 0.02;
        Vector3 { x, y, z }
    }

    /// The terrain's surface normal at (x, z) (up without a map): a terrain hit's normal, which
    /// `Socket_Free` aligns the deployable to.
    fn terrain_normal(&self, x: f32, z: f32) -> PVec3 {
        let e = 0.5;
        let h = |x, z| self.sh.ground(x, z);
        let (Some(xp), Some(xm), Some(zp), Some(zm)) = (h(x + e, z), h(x - e, z), h(x, z + e), h(x, z - e)) else {
            return PVec3 { x: 0.0, y: 1.0, z: 0.0 };
        };
        let (nx, nz) = (-(xp - xm) / (2.0 * e), -(zp - zm) / (2.0 * e));
        let l = (nx * nx + 1.0 + nz * nz).sqrt();
        PVec3 { x: nx / l, y: 1.0 / l, z: nz / l }
    }

    /// Planner `DoPlace` of `block` (a deployable prefab) on the terrain at `at`.
    pub async fn place_on_ground(&mut self, held: u64, block: u32, at: &Vector3) -> Result<Outcome> {
        let normal = self.terrain_normal(at.x, at.z);
        self.place_on(held, block, at, (0, 0), normal).await
    }

    /// Planner `DoPlace` of `block` on the surface of entity `target` (0 = the terrain) at `at`,
    /// onto its female socket `socket` (StringPool id; 0 = none).
    /// Gotcha: with a target, DoPlace reads ray/position/normal in its local space
    /// (`transform.TransformPoint`); the target's pose is taken as upright (yaw only).
    pub async fn place_on(&mut self, held: u64, block: u32, at: &Vector3, (target, socket): (u64, u32), normal: PVec3) -> Result<Outcome> {
        self.face(at)?;
        let v = self.view();
        let from = eye(&v);
        let d = Vector3 { x: at.x - from.x, y: at.y - from.y, z: at.z - from.z };
        let l = (d.x * d.x + d.y * d.y + d.z * d.z).sqrt().max(1e-3);
        let dir = Vector3 { x: d.x / l, y: d.y / l, z: d.z / l };
        let yaw = self.client()?.mover_mut().map_or(0.0, |m| m.yaw);
        let pose = (target != 0).then(|| self.client().ok()?.cache.get(target).map(|e| (e.pos.clone(), e.rot.y))).flatten();
        let (at, from, dir, normal) = match pose {
            Some((o, ry)) => {
                let n = Vector3 { x: normal.x, y: normal.y, z: normal.z };
                (local_point(&o, ry, at), local_point(&o, ry, &from), local_dir(ry, &dir), v3(&local_dir(ry, &n)))
            }
            None => (at.clone(), from, dir, normal),
        };
        let at = &at;
        let msg = CreateBuilding {
            block_id: block,
            entity: rsf_proto::generated::global::NetworkableId(target),
            socket,
            onterrain: socket == 0,
            position: v3(at),
            normal,
            ray: Ray {
                origin: v3(&from),
                direction: v3(&dir),
            },
            rotation: PVec3 { x: 0.0, y: yaw, z: 0.0 },
            ..CreateBuilding::default()
        };
        let bytes = msg.to_bytes().unwrap_or_default();
        let args = json!({"block": block, "pos": [at.x, at.y, at.z]});
        self.intent("rpc", "Planner.DoPlace", args, held, 1000, |c| {
            c.rpc(held, DO_PLACE, bytes)
        })
        .await
    }

    /// The nearest entity of `prefab` within `r` m that was not in `before`.
    pub fn new_entity(&self, before: &View, prefab: u32, r: f32) -> Option<Near> {
        self.view()
            .near
            .into_iter()
            .find(|n| n.prefab == prefab && n.dist <= r && !before.near.iter().any(|b| b.id == n.id))
    }

    /// Places a wooden box near us, or spawns one where nothing can be built; its entity once the
    /// server spawned it.
    pub async fn place_box(&mut self) -> Result<Option<Near>> {
        let paused = self.board().borrow().no_place_until.is_some_and(|t| t > std::time::Instant::now());
        if !paused && let Some(h) = self.wield(item::BOX, 1).await? {
            let before = self.view();
            let at = self.ground_ahead(2.0);
            let o = self.place_on_ground(h.entity, prefab::WOODBOX, &at).await?;
            // "Cannot build this close to Harbor" (vanilla's text, no token).
            if o.toasts.iter().any(|t| t.contains("close to")) {
                let a = self.rng.range_f32(0.0, std::f32::consts::TAU);
                self.sh.relocate_rally(self.idx, a);
            }
            if let Some(b) = self.new_entity(&before, prefab::WOODBOX, 6.0) {
                return Ok(Some(b));
            }
        }
        let at = self.ground_ahead(2.0);
        self.spawn_entity(prefab::WOODBOX, &at).await
    }

    /// Admin `entity.spawn <prefab file name> <at> <dir>`, facing us; the new entity once it
    /// arrived (`None` when the name is not one prefab's, or nothing came).
    pub async fn spawn_entity(&mut self, prefab: u32, at: &Vector3) -> Result<Option<Near>> {
        let before = self.view();
        let stem = self.sh.truth.short(prefab);
        let (dx, dz) = (before.pos.x - at.x, before.pos.z - at.z);
        let l = dx.hypot(dz).max(1e-3);
        let line = format!("entity.spawn {stem} {:.2},{:.2},{:.2} {:.3},0,{:.3}", at.x, at.y, at.z, dx / l, dz / l);
        let args = json!([stem, [at.x, at.y, at.z]]);
        self.intent("setup", "entity.spawn", args, 0, 1500, |c| c.console(&line)).await?;
        // The reply can end the intent's wait before the entity's snapshot is in.
        for _ in 0..8 {
            if let Some(n) = self.new_entity(&before, prefab, 12.0) {
                return Ok(Some(n));
            }
            self.idle(150).await?;
        }
        Ok(None)
    }

    /// Admin `entid kill <id>`: removes what a step spawned.
    pub async fn kill_entity(&mut self, id: u64) -> Result<()> {
        let line = format!("entid kill {id}");
        self.intent("setup", "global.entid", json!(["kill", id]), 0, 600, |c| c.console(&line)).await.map(|_| ())
    }

    /// Sends the surface RPC `(type, name, id)` (`id` when the surface lacks the name).
    pub async fn rpc_named(
        &mut self,
        (ty, name, fallback_id): (&str, &str, u32),
        target: u64,
        args: Vec<u8>,
        json_args: serde_json::Value,
        settle_ms: u64,
    ) -> Result<Outcome> {
        let id = self.sh.surface.rpc_by_name(name).map_or(fallback_id, |e| e.id);
        let key = format!("{ty}.{name}");
        self.intent("rpc", &key, json_args, target, settle_ms, |c| c.rpc(target, id, args))
            .await
    }

    /// Moves `item` into `container` (any free slot).
    pub async fn move_item(&mut self, item: u64, container: u64) -> Result<Outcome> {
        let own = self.view().own_id;
        let args = json!([item, container, -1, 0, 0]);
        self.intent("rpc", "PlayerInventory.MoveItem", args, own, 600, |c| {
            c.act(Action::MoveItem { item, container, slot: -1, amount: 0 })
        })
        .await
    }

    pub async fn end_loot(&mut self) -> Result<Outcome> {
        self.intent("console", "inventory.endloot", serde_json::Value::Null, 0, 400, |c| {
            c.act(Action::EndLoot)
        })
        .await
    }
}

/// `Planner.DoPlace`.
pub const DO_PLACE: u32 = 1_872_774_636;

/// String args as `NetWrite.String`.
pub fn str_arg(s: &str) -> Vec<u8> {
    let mut b = (s.len() as u32).to_le_bytes().to_vec();
    b.extend(s.as_bytes());
    b
}
