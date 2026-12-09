//! `ConVar.PatrolHelicopter` (`[Factory("heli")]`: `heli.guns`, …).

use bevy_ecs::prelude::*;

#[derive(Resource, Debug, Clone, Copy)]
pub struct Convars {
    pub lifetime_minutes: f32,
    pub guns: i32,
    pub bullet_damage_scale: f32,
    pub bullet_accuracy: f32,
}

impl Default for Convars {
    fn default() -> Self {
        Self { lifetime_minutes: 30.0, guns: 1, bullet_damage_scale: 1.0, bullet_accuracy: 2.0 }
    }
}

impl Convars {
    /// `heli.*`: whether `name` is one (then set from `value`).
    pub fn set(world: &mut World, name: &str, value: &str) -> bool {
        let Some(field) = name.strip_prefix("heli.") else { return false };
        let mut c = world.get_resource_or_insert_with(Convars::default);
        let (fl, int) = (value.parse::<f32>().ok(), value.parse::<f32>().ok().map(|v| v as i32)); // as-ok: convar parse
        match field {
            "lifetimeminutes" => c.lifetime_minutes = fl.unwrap_or(c.lifetime_minutes),
            "guns" => c.guns = int.unwrap_or(c.guns),
            "bulletdamagescale" => c.bullet_damage_scale = fl.unwrap_or(c.bullet_damage_scale),
            "bulletaccuracy" => c.bullet_accuracy = fl.unwrap_or(c.bullet_accuracy),
            _ => return false,
        }
        true
    }
}
