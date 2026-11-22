//! `Effect.Init` / `InitWithSourceEntity` / `Clear` over the network `EffectData` plus the
//! server-only fields, and `Effect.server.CanPlayImpactEffect` / `HandleWeaponEffects`'s choice,
//! `Projectile`'s material ids (Effect.cs:208-245, 356-411; Projectile.cs:230-246).
//! Breadth pass: unwired; `combat::effects` holds the live sends.

use rsf_physics::Vec3 as PVec3;
use rsf_proto::generated::global::{EffectData, NetworkableId};

use crate::truth::StringPool;

/// `Effect`: `EffectData` and what the server keeps beside it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EffectState {
    pub data: EffectData,
    pub up_dir: PVec3,
    pub world_pos: PVec3,
    pub world_nrm: PVec3,
    pub attached: bool,
    pub pooled_string: Option<String>,
    pub broadcast: bool,
    /// `targets` (connection user ids); `None` = null.
    pub targets: Option<Vec<u64>>,
}

fn proto(v: PVec3) -> rsf_proto::generated::unityengine::Vector3 {
    rsf_proto::generated::unityengine::Vector3 { x: v.x, y: v.y, z: v.z }
}

impl EffectState {
    /// port: Effect.Clear
    #[crate::probe::hit]
    pub fn clear(&mut self) {
        self.data = EffectData::default();
        self.up_dir = PVec3::ZERO;
        self.world_pos = PVec3::ZERO;
        self.world_nrm = PVec3::ZERO;
        self.attached = false;
        self.pooled_string = None;
        self.broadcast = false;
        self.targets = None;
    }

    /// port: Effect.Init(Type,BaseEntity,UInt32,Vector3,Vector3,Connection) — attached to `ent`
    /// (`ent_net_id`: `Some(None)` = an invalid entity, logged; `None` = null).
    #[crate::probe::hit]
    pub fn init_attached(&mut self, fxtype: u32, ent_net_id: Option<Option<u64>>, bone_id: u32, pos_local: PVec3, norm_local: PVec3, source: Option<u64>) {
        self.clear();
        self.data.r#type = fxtype;
        self.attached = true;
        self.data.origin = proto(pos_local);
        self.data.normal = proto(norm_local);
        if matches!(ent_net_id, Some(None)) {
            tracing::warn!("Effect.Init - invalid entity");
        }
        self.data.entity = NetworkableId(ent_net_id.flatten().unwrap_or(0));
        self.data.source = source.unwrap_or(0);
        self.data.bone = bone_id;
    }

    /// port: Effect.Init(Type,Vector3,Vector3,Connection) — a world effect.
    #[crate::probe::hit]
    pub fn init_world(&mut self, fxtype: u32, pos_world: PVec3, norm_world: PVec3, source: Option<u64>) {
        self.clear();
        self.data.r#type = fxtype;
        self.attached = false;
        self.world_pos = pos_world;
        self.data.origin = proto(pos_world);
        self.world_nrm = norm_world;
        self.data.normal = proto(norm_world);
        self.data.source = source.unwrap_or(0);
    }

    /// port: Effect.InitWithSourceEntity — a world effect naming its (valid) source entity.
    #[crate::probe::hit]
    pub fn init_with_source_entity(&mut self, fxtype: u32, source_entity: Option<u64>, pos_world: PVec3, norm_world: PVec3, source: Option<u64>) {
        self.init_world(fxtype, pos_world, norm_world, source);
        self.data.source_entity = NetworkableId(source_entity.unwrap_or(0));
    }
}

/// port: Projectile.FleshMaterialID — `StringPool.Get("flesh")`.
#[crate::probe::hit]
pub fn flesh_material_id(pool: &StringPool) -> u32 {
    pool.get("flesh")
}

/// port: Projectile.WaterMaterialID — `StringPool.Get("Water")`.
#[crate::probe::hit]
pub fn water_material_id(pool: &StringPool) -> u32 {
    pool.get("Water")
}

/// port: Effect.server.CanPlayImpactEffect — not a dry-material hit under the water surface
/// (`under_water` = `WaterLevel.Test(hitPositionWorld, waves: false, volumes: false)`).
#[crate::probe::hit]
pub fn can_play_impact_effect(pool: &StringPool, has_water_map: bool, hit_material: u32, under_water: impl FnOnce() -> bool) -> bool {
    !(has_water_map && hit_material != water_material_id(pool) && hit_material != flesh_material_id(pool) && under_water())
}

/// Where `HandleWeaponEffects` plays the melee strike effect.
#[derive(Debug, Clone, PartialEq)]
pub enum StrikeEffect {
    /// On the hit entity at its bone, local point and normal.
    Attached { path: String, entity: bevy_ecs::entity::Entity, bone: u32, pos_local: PVec3, norm_local: PVec3 },
    World { path: String, pos: PVec3, normal: PVec3 },
}

/// port: Effect.server.HandleWeaponEffects — a melee weapon's `GetStrikeEffectPath(material)`;
/// `strike_path` is `None` when the weapon prefab is not a `BaseMelee` (or missing).
#[crate::probe::hit]
pub fn handle_weapon_effects(info: &super::hit::HitInfo, hit_entity_valid: bool, strike_path: Option<String>) -> Option<StrikeEffect> {
    let path = strike_path?;
    match info.hit_entity.filter(|_| hit_entity_valid) {
        Some(entity) => Some(StrikeEffect::Attached {
            path,
            entity,
            bone: info.hit_bone,
            pos_local: info.hit_position_local,
            norm_local: info.hit_normal_local,
        }),
        None => Some(StrikeEffect::World { path, pos: info.hit_position_world, normal: info.hit_normal_world }),
    }
}
