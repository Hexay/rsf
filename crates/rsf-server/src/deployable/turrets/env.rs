//! The engine side of `rsf_deploy::turrets::{TurretEnv, gun_trap::GunTrapEnv}`.

use bevy_ecs::prelude::*;
use rsf_deploy::env::Env;
use rsf_deploy::turrets::gun_trap::GunTrapEnv;
use rsf_deploy::turrets::{Hit, HitEntity, Occupant, TurretEnv};
use rsf_physics::Vec3 as PVec3;

use super::{GunTrapQueue, contents};
use crate::clocks::sentry::scan;
use crate::combat::hit::HitInfo;
use crate::deployable::ctx;
use crate::farming::entity_of;
use crate::loot::LootInventory;

fn p3(v: [f32; 3]) -> PVec3 {
    rsf_physics::v3(v[0], v[1], v[2])
}

fn a3(v: PVec3) -> [f32; 3] {
    [v.x, v.y, v.z]
}

pub struct WorldEnv<'w>(pub &'w mut World);

impl WorldEnv<'_> {
    fn ent(&self, id: u64) -> Option<Entity> {
        entity_of(self.0, id)
    }

    fn hit_entity(&self, e: Entity) -> HitEntity {
        let w = &*self.0;
        let player = scan::base_player(w, e);
        HitEntity {
            id: ctx::net_id(w, e),
            blocks_projectiles: scan::blocks_projectiles(w, Some(e)),
            combat: player || w.get::<crate::combat::hurt::Combat>(e).is_some(),
            flesh: player || ctx::is(w, e, "BaseNpc"),
        }
    }
}

impl Env for WorldEnv<'_> {
    fn can_build(&mut self, player: u64) -> bool {
        self.ent(player).is_some_and(|p| crate::privilege::lookup::can_build(self.0, p))
    }
}

impl TurretEnv for WorldEnv<'_> {
    fn realtime(&mut self) -> f32 {
        let t = crate::determinism::start::time(self.0);
        crate::sim::real_time(self.0, t)
    }

    fn trigger_contents(&mut self, turret: u64) -> Option<Vec<Option<Occupant>>> {
        let e = self.ent(turret)?;
        contents::trigger_contents(self.0, e)
    }

    fn privilege_destroyed(&mut self, privilege: u64) -> bool {
        self.ent(privilege).is_none()
    }

    fn get_privilege(&mut self, turret: u64) -> Option<u64> {
        let e = self.ent(turret)?;
        let p = crate::privilege::decay_entity_port::get_privilege(self.0, e, true)?;
        Some(ctx::net_id(self.0, p))
    }

    fn privilege_authed(&mut self, privilege: u64, player: u64) -> bool {
        let Some(e) = self.ent(privilege) else { return false };
        self.0.get::<crate::privilege::cupboard::Privilege>(e).is_some_and(|p| crate::privilege::privilege_port::is_authed_player(p, player))
    }

    fn trace_all(&mut self, origin: [f32; 3], dir: [f32; 3], radius: f32, max: f32, mask: i32) -> Vec<Hit> {
        scan::trace_all_r(self.0, p3(origin), p3(dir), radius, max, mask)
            .into_iter()
            .map(|(h, e)| Hit { entity: e.map(|e| self.hit_entity(e)), point: a3(h.point), normal: a3(h.normal), distance: h.distance })
            .collect()
    }

    fn eye_position(&mut self, turret: u64) -> [f32; 3] {
        self.ent(turret).map_or([0.0; 3], |e| a3(contents::eye(self.0, e)))
    }

    fn position(&mut self, turret: u64) -> [f32; 3] {
        self.ent(turret).and_then(|e| crate::entity::bounds::position(self.0, e)).map_or([0.0; 3], a3)
    }

    fn flags_changed(&mut self, turret: u64, old: i32, flags: i32) {
        let Some(e) = self.ent(turret) else { return };
        let changed = old ^ flags;
        for bit in (0..31).map(|b| 1 << b).filter(|b| changed & b != 0) {
            ctx::set_local(self.0, e, bit, flags & bit != 0);
        }
        ctx::update(self.0, e);
    }

    fn send_network_update_immediate(&mut self, turret: u64) {
        if let Some(e) = self.ent(turret) {
            ctx::update_now(self.0, e);
        }
    }

    fn run_effect(&mut self, path: &str, pos: [f32; 3], normal: [f32; 3]) {
        crate::combat::effects::run_at(self.0, path, p3(pos), p3(normal), 0);
    }

    fn queue_should_add(&mut self, turret: u64) -> bool {
        crate::entity::is_valid(self.0, self.ent(turret))
    }

    fn random_range(&mut self, min: f32, max: f32) -> f32 {
        crate::rand::range(self.0, "FlameTurret.MovementUpdate", min, max)
    }

    fn random_range_int(&mut self, min: i32, max: i32) -> i32 {
        crate::rand::range_int(self.0, "FlameTurret.MovementUpdate", min, max)
    }
}

impl GunTrapEnv for WorldEnv<'_> {
    fn items(&mut self, trap: u64) -> Vec<(i32, i32)> {
        let Some(e) = self.ent(trap) else { return Vec::new() };
        self.0.get::<LootInventory>(e).map_or_else(Vec::new, |i| i.0.items.iter().map(|it| (it.itemid, it.amount)).collect())
    }

    /// `Item.UseItem(1)` on the trap's `index`th item, removed when used up.
    fn use_item(&mut self, trap: u64, index: usize) {
        let Some(e) = self.ent(trap) else { return };
        let Some(mut inv) = self.0.get_mut::<LootInventory>(e) else { return };
        let Some(item) = inv.0.items.get_mut(index) else { return };
        let uid = item.uid;
        let used_up = crate::item::take::use_item(item, 1);
        inv.0.dirty = true;
        if used_up {
            inv.0.remove(uid);
        }
    }

    fn base_server_init(&mut self, _trap: u64) {}

    fn base_do_server_destroy(&mut self, _trap: u64) {}

    fn scan_queue_add(&mut self, trap: u64) {
        let mut q = self.0.get_resource_or_insert_with(GunTrapQueue::default);
        if !q.0.contains(&trap) {
            q.0.push(trap);
        }
    }

    fn scan_queue_remove(&mut self, trap: u64) {
        if let Some(mut q) = self.0.get_resource_mut::<GunTrapQueue>()
            && let Some(i) = q.0.iter().position(|&t| t == trap)
        {
            q.0.swap_remove(i);
        }
    }

    fn run_effect_on(&mut self, path: &str, trap: u64, bone: u32) {
        if let Some(e) = self.ent(trap) {
            crate::combat::effects::run_on(self.0, path, e, bone, PVec3::ZERO, PVec3::ZERO, 0, 0);
        }
    }

    fn muzzle(&mut self, trap: u64) -> ([f32; 3], [f32; 3]) {
        self.ent(trap).map_or(([0.0; 3], [0.0, 0.0, 1.0]), |e| {
            let (p, f) = contents::muzzle(self.0, e);
            (a3(p), a3(f))
        })
    }

    fn aim_cone_direction(&mut self, cone: f32, forward: [f32; 3]) -> [f32; 3] {
        a3(crate::weapons::launcher::aim_cone_direction(self.0, cone, p3(forward)))
    }

    fn rpc_fire_gun(&mut self, trap: u64, end: [f32; 3]) {
        if let Some(e) = self.ent(trap) {
            ctx::rpc_group(self.0, e, "CLIENT_FireGun", ctx::Args::new().vec3(end));
        }
    }

    /// `new HitInfo(trap, entity, type, amount, point)` (PointStart = the trap's position).
    fn attack(&mut self, trap: u64, target: u64, damage_type: i32, amount: f32, point: [f32; 3]) {
        let (Some(src), Some(t)) = (self.ent(trap), self.ent(target)) else { return };
        let start = crate::entity::bounds::position(self.0, src).unwrap_or_default();
        let mut info = HitInfo::new_damage(Some(src), t, damage_type as usize, amount, p3(point), start);
        crate::melee::on_attacked(self.0, t, &mut info);
    }

    fn impact_effect(&mut self, point: [f32; 3], normal: [f32; 3]) {
        let material = ctx::pooled(self.0, "Flesh");
        let info = HitInfo { hit_position_world: p3(point), hit_normal_world: p3(normal), hit_material: material, ..Default::default() };
        crate::combat::effects::impact_effect(self.0, &info, None);
    }
}
