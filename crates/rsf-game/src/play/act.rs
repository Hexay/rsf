//! The player's actions, shared by the key bindings (`input`) and the autopilot: hold a belt
//! slot, swing the held melee tool at the crosshair, use (pick up / open) what it is on, move
//! and drop items. Each sends an `rsf_client::Action` through the live session.

use super::aim::{Aim, USE_DISTANCE};
use super::interact::{Use, UseKinds};
use super::items::Items;
use crate::assets::AssetDb;
use crate::net::LiveSession;
use crate::net::entities::EntityFeed;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use rsf_client::gather::ids::{ROCK, WOOD};
use rsf_client::inventory::BELT;
use rsf_client::{Action, MeleeHit};
use rsf_net::Vector3;
use rsf_physics::layers::layer;

/// Margin over the weapon's `repeatDelay`, so a swing never reaches the server inside its
/// attack cooldown.
const COOLDOWN_MARGIN: f32 = 0.05;

/// The active belt item and the swing cooldown.
#[derive(Resource, Default)]
pub struct Hand {
    /// Item uid; 0 = nothing.
    pub active: u64,
    pub next_swing: f32,
}

#[derive(Debug, PartialEq)]
pub enum Swing {
    /// PlayerAttack on this entity (0 = world).
    Hit(u64),
    Air,
    Cooling,
    /// Nothing held, not a melee tool, or no item definitions yet.
    NoMelee,
}

#[derive(SystemParam)]
pub struct Act<'w> {
    session: Option<Res<'w, LiveSession>>,
    pub feed: Res<'w, EntityFeed>,
    pub items: Res<'w, Items>,
    pub aim: Res<'w, Aim>,
    pub hand: ResMut<'w, Hand>,
    kinds: ResMut<'w, UseKinds>,
    db: Res<'w, AssetDb>,
    time: Res<'w, Time<Real>>,
}

fn vec(v: rsf_physics::Vec3) -> Vector3 {
    Vector3 {
        x: v.x,
        y: v.y,
        z: v.z,
    }
}

impl Act<'_> {
    pub fn send(&self, a: Action) {
        match &self.session {
            Some(s) => s.0.act(a),
            None => warn!("no live session for {a:?}"),
        }
    }

    /// (uid, amount) of the item in belt slot `slot` (0-based).
    pub fn belt_item(&self, slot: i32) -> Option<(u64, i32)> {
        let belt = self.feed.state.inventory.containers[BELT].as_ref()?;
        belt.contents
            .iter()
            .find(|i| i.slot == slot)
            .map(|i| (i.uid.0, i.amount))
    }

    /// Belt slot `slot` (0-based): holds its item, or holsters when it is already held or empty.
    pub fn hold_slot(&mut self, slot: i32) -> u64 {
        let item = self.belt_item(slot).map_or(0, |i| i.0);
        let item = if item == self.hand.active { 0 } else { item };
        self.hold(item);
        item
    }

    pub fn hold(&mut self, item: u64) {
        self.hand.active = item;
        self.send(Action::Hold(item));
    }

    /// Drops the hold once the server no longer has the item in our inventory.
    pub fn forget_lost_item(&mut self) {
        let a = self.hand.active;
        if a != 0 && self.feed.state.inventory.find(a).is_none() {
            self.hold(0);
        }
    }

    /// One swing of the held melee tool; it hits the crosshair's target within the tool's reach.
    pub fn swing(&mut self) -> Swing {
        let now = self.time.elapsed_secs();
        let Some(melee) = self
            .items
            .of_item(&self.feed.state, self.hand.active)
            .and_then(|d| d.melee)
        else {
            return Swing::NoMelee;
        };
        if now < self.hand.next_swing {
            return Swing::Cooling;
        }
        self.hand.next_swing = now + melee.repeat_delay + COOLDOWN_MARGIN;
        match self.aim.hit.filter(|h| h.distance <= melee.max_distance) {
            Some(h) => {
                let material = if h.layer == layer::TREE { WOOD } else { ROCK };
                self.send(Action::Attack(MeleeHit {
                    target: h.entity,
                    start: vec(self.aim.eye),
                    end: vec(h.point),
                    normal: vec(h.normal),
                    material,
                }));
                Swing::Hit(h.entity)
            }
            None => {
                self.send(Action::Swing);
                Swing::Air
            }
        }
    }

    /// A prefab's file name without extension, e.g. `hemp-collectable`.
    pub fn db_prefab_name(&self, prefab_id: u32) -> Option<String> {
        let path = self.db.catalog.pool_path(prefab_id)?;
        let file = path.rsplit('/').next().unwrap_or(&path);
        Some(file.strip_suffix(".prefab").unwrap_or(file).to_string())
    }

    /// The use the crosshair's entity offers within reach.
    pub fn use_target(&mut self) -> Option<(u64, Use)> {
        let h = self.aim.hit.filter(|h| h.entity != 0 && h.distance <= USE_DISTANCE)?;
        let prefab = self.feed.cache.get(h.entity)?.prefab_id;
        Some((h.entity, self.kinds.kind(&self.db, prefab)?))
    }

    /// E: picks up or opens the crosshair's entity.
    pub fn use_it(&mut self) -> Option<(u64, Use)> {
        let (id, u) = self.use_target()?;
        self.send(match u {
            Use::Pickup => Action::Pickup(id),
            Use::Loot => Action::OpenLoot(id),
        });
        Some((id, u))
    }
}
