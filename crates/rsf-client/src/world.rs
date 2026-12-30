//! Client-side entity cache, fed by the server's entity and visibility messages (research/08 §5-6).

use std::collections::{HashMap, HashSet};

use rsf_net::{Packet, Vector3};
use rsf_proto::generated::protobuf::Entity;

/// `BasePlayer.PlayerFlags` bits the client reacts to (BasePlayer.cs:163).
pub mod player_flags {
    pub const RECEIVING_SNAPSHOT: i32 = 8;
    pub const SLEEPING: i32 = 0x10;
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayerInfo {
    pub userid: u64,
    pub name: String,
    pub flags: i32,
    pub health: f32,
    /// `BaseCombatEntity.LifeState`: 0 alive, 1 dead.
    pub lifestate: i32,
    /// The mountable it sits on, 0 when none.
    pub mounted: u64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct CachedEntity {
    pub id: u64,
    pub prefab_id: u32,
    pub group: u32,
    pub pos: Vector3,
    pub rot: Vector3,
    pub flags: i32,
    pub parent: u64,
    pub player: Option<PlayerInfo>,
    pub health: Option<f32>,
    /// A siege gun's `ballistaGun.aimDir`.
    pub aim_dir: Option<Vector3>,
    pub phone_number: Option<i32>,
    /// `BaseEntity.syncVars` as last sent: a sculpture's crc.
    pub sync_vars: Vec<u8>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CacheStats {
    pub snapshots: u64,
    pub positions: u64,
    pub destroyed: u64,
    pub group_enters: u64,
    pub group_leaves: u64,
}

#[derive(Debug, Default)]
pub struct EntityCache {
    own_userid: u64,
    own: Option<u64>,
    entities: HashMap<u64, CachedEntity>,
    groups: HashSet<u32>,
    pub stats: CacheStats,
}

impl EntityCache {
    pub fn new(own_userid: u64) -> Self {
        Self {
            own_userid,
            ..Self::default()
        }
    }

    /// Applies an entity/visibility packet; false for any other type.
    pub fn apply(&mut self, p: &Packet) -> bool {
        match p {
            Packet::Entities(e) => self.upsert(&e.entity),
            Packet::EntityPosition(m) => {
                self.stats.positions += 1;
                if let Some(e) = self.entities.get_mut(&m.id) {
                    e.pos = m.position.clone();
                    e.rot = m.rotation.clone();
                    e.parent = m.parent.unwrap_or(0);
                }
            }
            Packet::EntityFlags(m) => {
                if let Some(e) = self.entities.get_mut(&m.id) {
                    e.flags = m.flags;
                }
            }
            // the first var starts the saved bytes; later ones would need each type's layout
            Packet::SyncVar(m) if m.var == 0 => {
                if let Some(e) = self.entities.get_mut(&m.entity) {
                    let rest = e.sync_vars.split_off(m.value.len().min(e.sync_vars.len()));
                    e.sync_vars = [m.value.clone(), rest].concat();
                }
            }
            Packet::EntityDestroy(m) => {
                self.stats.destroyed += 1;
                self.entities.remove(&m.id);
                if self.own == Some(m.id) {
                    self.own = None;
                }
            }
            Packet::GroupChange(m) => {
                if let Some(e) = self.entities.get_mut(&m.id) {
                    e.group = m.group;
                }
            }
            Packet::GroupEnter(g) => {
                self.stats.group_enters += 1;
                self.groups.insert(g.0);
            }
            Packet::GroupLeave(g) => self.leave_group(g.0),
            Packet::GroupDestroy(g) => self.leave_group(g.0),
            _ => return false,
        }
        true
    }

    fn leave_group(&mut self, group: u32) {
        if self.groups.remove(&group) {
            self.stats.group_leaves += 1;
        }
        let own = self.own;
        self.entities
            .retain(|id, e| e.group != group || Some(*id) == own);
    }

    /// `Entities` carries a full save of the entity, never a delta: replace what is cached.
    fn upsert(&mut self, e: &Entity) {
        let Some(net) = e.base_networkable.as_deref() else {
            return;
        };
        self.stats.snapshots += 1;
        let id = net.uid.0;
        let base = e.base_entity.as_deref();
        let combat = e.base_combat.as_deref();
        let player = e.base_player.as_deref().map(|p| PlayerInfo {
            userid: p.userid,
            name: p.name.clone().unwrap_or_default(),
            flags: p.player_flags,
            health: combat.map_or(p.health, |c| c.health),
            lifestate: combat.map_or(0, |c| c.state),
            mounted: p.mounted.0,
        });
        if player.as_ref().is_some_and(|p| p.userid == self.own_userid) {
            self.own = Some(id);
        }
        self.entities.insert(
            id,
            CachedEntity {
                id,
                prefab_id: net.prefab_id,
                group: net.group,
                pos: base.map(|b| b.pos.clone()).unwrap_or_default(),
                rot: base.map(|b| b.rot.clone()).unwrap_or_default(),
                flags: base.map_or(0, |b| b.flags),
                parent: e.parent.as_deref().map_or(0, |p| p.uid.0),
                player,
                health: combat.map(|c| c.health),
                aim_dir: e.ballista_gun.as_deref().map(|g| g.aim_dir.clone()),
                phone_number: e.telephone.as_deref().map(|t| t.phone_number),
                sync_vars: base.and_then(|b| b.sync_vars.clone()).unwrap_or_default(),
            },
        );
    }

    pub fn own_player(&self) -> Option<&CachedEntity> {
        self.own.and_then(|id| self.entities.get(&id))
    }

    pub fn own_userid(&self) -> u64 {
        self.own_userid
    }

    /// The lowest id of a cached entity of `prefab`.
    pub fn find_prefab(&self, prefab: u32) -> Option<u64> {
        self.entities
            .values()
            .filter(|e| e.prefab_id == prefab)
            .map(|e| e.id)
            .min()
    }

    pub fn get(&self, id: u64) -> Option<&CachedEntity> {
        self.entities.get(&id)
    }

    pub fn len(&self) -> usize {
        self.entities.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entities.is_empty()
    }

    pub fn groups(&self) -> usize {
        self.groups.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = &CachedEntity> {
        self.entities.values()
    }

    pub fn players(&self) -> impl Iterator<Item = &CachedEntity> {
        self.entities.values().filter(|e| e.player.is_some())
    }
}

#[cfg(test)]
#[path = "tests/world.rs"]
mod tests;
