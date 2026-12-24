//! rsf-ai `Livestock`'s members over the World for one animal: `LivestockEnv` + `ConditionEnv`
//! (the needs queue's `TickCondition`, a fresh spawn's `ServerInit`: `spawn_env`).

use bevy_ecs::prelude::*;
use rsf_ai::livestock::{ConditionEnv, LivestockEnv};
use rsf_ai::math::V3;

use crate::combat::health_port;
use crate::combat::hit::HitInfo;
use crate::entity::{NetId, NetIndex, Networkable, Transform};

pub struct WorldEnv<'a> {
    pub world: &'a mut World,
    pub e: Entity,
    pub night: bool,
    /// `SetHealth`/`Die` reach the world (`condition::Condition::health_writes`).
    pub writes: bool,
    /// Inside `Spawn`, before its send: a flag write's `SendNetworkUpdate` returns (`!isSpawned`).
    pub pre_spawn: bool,
    pub out: Outputs,
}

/// `ServerInit`'s and the timers' traffic with the host (`spawn_env`): queued sync var ids and
/// started timers out, `Translate.allServerLanguages` in, SpawnDung's created item until its Drop.
#[derive(Debug, Default)]
pub struct Outputs {
    pub queued: Vec<u8>,
    pub timers: Vec<(i32, f32)>,
    pub languages: Vec<String>,
    pub dung: Option<crate::item::Item>,
    /// `ReplaceWith`'s old animal while `TransferStateTo` runs on its replacement (`grow`).
    pub replacing: Option<Entity>,
}

impl WorldEnv<'_> {
    pub fn of(&self, id: u64) -> Option<Entity> {
        self.world.get_resource::<NetIndex>()?.0.get(&NetId(id)).copied()
    }
    fn dead(&self, e: Option<Entity>) -> bool {
        e.and_then(|e| self.world.get::<crate::combat::hurt::Combat>(e)).is_some_and(|c| c.dead)
    }
}

impl LivestockEnv for WorldEnv<'_> {
    fn time(&self) -> f32 {
        self.world.resource::<crate::sim::SimTime>().seconds()
    }
    fn has_flag(&self, flag: u32) -> bool {
        crate::entity::state_port::has_flag(self.world, self.e, flag as i32)
    }
    fn set_flag_networked(&mut self, flag: u32, value: bool) {
        if self.pre_spawn {
            crate::base::flags::set_local(self.world, self.e, flag as i32, value);
        } else {
            super::herd::set_networked_flag(self.world, self.e, flag as i32, value);
        }
    }
    fn is_night(&self) -> bool {
        self.night
    }
    fn entity_exists(&mut self, id: u64) -> bool {
        self.of(id).is_some()
    }
    fn entity_position(&mut self, id: u64) -> Option<V3> {
        let p = self.world.get::<Transform>(self.of(id)?)?.position;
        Some([p.x, p.y, p.z])
    }
    fn is_destroyed(&mut self, id: u64) -> bool {
        self.of(id).is_none()
    }
    fn is_dead(&mut self, id: u64) -> bool {
        self.dead(self.of(id))
    }
    fn own_is_dead(&mut self) -> bool {
        self.dead(Some(self.e))
    }
    fn own_position(&mut self) -> V3 {
        let p = self.world.get::<Transform>(self.e).map(|t| t.position).unwrap_or_default();
        [p.x, p.y, p.z]
    }
    fn player_dead_sleeping_or_destroyed(&mut self, id: u64) -> bool {
        let Some(p) = self.of(id) else { return true };
        self.dead(Some(p)) || crate::entity::player_flags::is_sleeping(self.world, p)
    }
    fn own_id(&self) -> u64 {
        self.world.get::<Networkable>(self.e).map_or(0, |n| n.id.0)
    }
}

impl ConditionEnv for WorldEnv<'_> {
    fn max_health(&mut self) -> f32 {
        health_port::max_health(self.world, self.e)
    }
    fn health(&mut self) -> f32 {
        health_port::get_health(self.world, self.e)
    }
    fn set_health(&mut self, v: f32) {
        if self.writes {
            health_port::set_health_and_send(self.world, self.e, v);
        }
    }
    fn die(&mut self, hunger: Option<f32>) {
        if !self.writes {
            return;
        }
        let info = hunger.map(|h| {
            let mut info = HitInfo { hit_entity: Some(self.e), ..Default::default() };
            info.damage_types.0[crate::combat::damage::HUNGER] += h;
            info
        });
        if crate::combat::hurt::die(self.world, self.e) {
            crate::animal::on_died(self.world, self.e, info.as_ref());
        }
    }
}
