//! The engine side of `rsf_deploy::turrets::flame::FlameEnv`.

use bevy_ecs::prelude::*;
use rsf_deploy::turrets::flame::FlameEnv;
use rsf_physics::Vec3 as PVec3;

use super::WorldEnv;
use crate::loot::LootInventory;
use crate::weapons::radius_damage::{RadiusDamage, radius_damage};

fn p3(v: [f32; 3]) -> PVec3 {
    rsf_physics::v3(v[0], v[1], v[2])
}

impl WorldEnv<'_> {
    fn fuel_index(&self, e: Entity) -> Option<usize> {
        self.0.get::<LootInventory>(e)?.0.items.iter().position(|it| it.position == 0)
    }
}

impl FlameEnv for WorldEnv<'_> {
    fn fuel_slot(&mut self, turret: u64) -> Option<i32> {
        let e = crate::farming::entity_of(self.0, turret)?;
        let i = self.fuel_index(e)?;
        self.0.get::<LootInventory>(e).map(|inv| inv.0.items[i].amount)
    }

    /// `slot.UseItem(n)`; the analytics call is server bookkeeping only.
    fn use_fuel_item(&mut self, turret: u64, n: i32) {
        let Some(e) = crate::farming::entity_of(self.0, turret) else { return };
        let Some(i) = self.fuel_index(e) else { return };
        let Some(mut inv) = self.0.get_mut::<LootInventory>(e) else { return };
        let item = &mut inv.0.items[i];
        let uid = item.uid;
        let used_up = crate::item::take::use_item(item, n);
        inv.0.dirty = true;
        if used_up {
            inv.0.remove(uid);
        }
    }

    fn queue_add(&mut self, turret: u64) {
        if crate::entity::is_valid(self.0, crate::farming::entity_of(self.0, turret)) {
            super::queue_add(self.0, |q| &mut q.flame_turrets, turret);
        }
    }

    fn base_server_init(&mut self, _turret: u64) {}

    fn invoke_repeating_movement(&mut self, turret: u64, delay: f32, repeat: f32) {
        if let Some(e) = crate::farming::entity_of(self.0, turret) {
            super::flame::invoke_movement(self.0, e, delay, repeat);
        }
    }

    fn aim_direction(&mut self, turret: u64, aim: [f32; 3]) -> [f32; 3] {
        let Some(e) = crate::farming::entity_of(self.0, turret) else { return [0.0, 0.0, 1.0] };
        let local = crate::math::unity::builtins::euler3(aim[0], aim[1], aim[2]).rotate(rsf_physics::v3(0.0, 0.0, 1.0));
        let d = crate::entity::bounds::rotation_of(self.0, e).rotate(local);
        [d.x, d.y, d.z]
    }

    fn sphere_cast(&mut self, origin: [f32; 3], dir: [f32; 3], radius: f32, max: f32, mask: i32) -> Option<([f32; 3], f32)> {
        let h = crate::events::heli::flight::sphere_cast(self.0, p3(origin), p3(dir), radius, max, mask)?;
        Some(([h.point.x, h.point.y, h.point.z], h.distance))
    }

    fn radius_damage(&mut self, turret: u64, pos: [f32; 3], radii: (f32, f32), damage: &[(i32, f32)], mask: i32, los: bool) {
        let Some(e) = crate::farming::entity_of(self.0, turret) else { return };
        let p = RadiusDamage {
            attacker: Some(e),
            weapon: Some(e),
            pos: p3(pos),
            min_radius: radii.0,
            radius: radii.1,
            damage: damage.iter().map(|&(t, a)| (t as usize, a)).collect(),
            layers: mask,
            no_line_of_sight: !los,
            ..Default::default()
        };
        radius_damage(self.0, &p);
    }

    /// `CreateEntity(path, pos)`, `creatorEntity = turret`, `Spawn()`.
    fn spawn_fireball(&mut self, turret: u64, path: &str, pos: [f32; 3]) {
        let creator = crate::farming::entity_of(self.0, turret);
        let Some(prefab) = self.0.resource::<crate::truth::Prefabs>().id_of(path) else { return };
        if let Some(f) = crate::weapons::fireball::spawn_fireball(self.0, prefab, p3(pos), None)
            && let Some(mut b) = self.0.get_mut::<crate::weapons::fireball::FireBall>(f)
        {
            b.creator = creator;
        }
    }
}
