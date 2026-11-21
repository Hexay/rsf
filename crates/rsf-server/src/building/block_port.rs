//! `BuildingBlock`'s wallpaper/colour/skin-cache state and its small overrides
//! (BuildingBlock.cs:100-130, 333-350, 506-545, 573-620, 700-730, 839-860, 960-1010). Breadth pass:
//! unwired; the live block is `block::Block` (grade, skin, model state) + `Placed`.

use bevy_ecs::prelude::*;
use rsf_proto::generated::protobuf::{BuildingBlock as ProtoBlock, Entity as ProtoEntity, SimpleUInt};

use super::block::{Block, Placed};
use super::defs::ConstructionGrade;
use crate::entity::NetworkDirty;

/// `BuildingGrade.Enum.None` / `Twigs` / `Count`.
const GRADE_NONE: i32 = -1;
const GRADE_TWIGS: i32 = 0;
const GRADE_COUNT: i32 = 5;

/// The `BuildingBlock` fields `Block` lacks.
#[derive(Component, Debug, Clone, PartialEq)]
pub struct BlockState {
    pub custom_colour: u32,
    pub wallpaper_id: u64,
    pub wallpaper_id2: u64,
    pub wallpaper_health: f32,
    pub wallpaper_health2: f32,
    pub wallpaper_rotation: f32,
    pub wallpaper_rotation2: f32,
    pub last_grade: i32,
    pub last_model_state: u64,
    pub last_skin_id: u64,
    pub last_custom_colour: u32,
    pub force_skin_refresh: bool,
    /// `currentSkin != null`.
    pub has_skin: bool,
    /// `placeholderRenderer` / `placeholderCollider` enabled.
    pub placeholder: bool,
    /// `baseProtection`: the grade asset's `damageProtecton` name.
    pub base_protection: Option<String>,
    /// `blockDefinition != null`.
    pub has_definition: bool,
}

impl Default for BlockState {
    fn default() -> Self {
        Self {
            custom_colour: 0,
            wallpaper_id: 0,
            wallpaper_id2: 0,
            wallpaper_health: -1.0,
            wallpaper_health2: -1.0,
            wallpaper_rotation: 0.0,
            wallpaper_rotation2: 0.0,
            last_grade: GRADE_NONE,
            last_model_state: 0,
            last_skin_id: 0,
            last_custom_colour: 0,
            force_skin_refresh: false,
            has_skin: false,
            placeholder: true,
            base_protection: None,
            has_definition: true,
        }
    }
}

/// port: BuildingBlock.get_modelState
#[crate::probe::hit]
pub fn model_state(world: &World, e: Entity) -> u64 {
    world.get::<Block>(e).map_or(0, |b| b.model_state)
}

/// port: BuildingBlock.set_modelState
#[crate::probe::hit]
pub fn set_model_state(world: &mut World, e: Entity, v: u64) {
    if let Some(mut b) = world.get_mut::<Block>(e) {
        b.model_state = v;
    }
}

/// port: BuildingBlock.get_customColour
#[crate::probe::hit]
pub fn custom_colour(world: &World, e: Entity) -> u32 {
    world.get::<BlockState>(e).map_or(0, |s| s.custom_colour)
}

/// port: BuildingBlock.set_customColour
#[crate::probe::hit]
pub fn set_custom_colour(s: &mut BlockState, v: u32) {
    s.custom_colour = v;
}

/// port: BuildingBlock.set_wallpaperID
#[crate::probe::hit]
pub fn set_wallpaper_id(s: &mut BlockState, v: u64) {
    s.wallpaper_id = v;
}

/// port: BuildingBlock.set_wallpaperID2
#[crate::probe::hit]
pub fn set_wallpaper_id2(s: &mut BlockState, v: u64) {
    s.wallpaper_id2 = v;
}

/// port: BuildingBlock.get_IsDemolishSupported
#[crate::probe::hit]
pub fn is_demolish_supported() -> bool {
    true
}

/// port: BuildingBlock.SupportsChildDeployables
#[crate::probe::hit]
pub fn supports_child_deployables() -> bool {
    true
}

/// port: BuildingBlock.CanReturnEmptyBuildingPrivilege
#[crate::probe::hit]
pub fn can_return_empty_building_privilege() -> bool {
    true
}

/// port: BuildingBlock.HasWallpaper()
#[crate::probe::hit]
pub fn has_wallpaper(s: &BlockState) -> bool {
    s.wallpaper_health > 0.0 || s.wallpaper_health2 > 0.0
}

/// port: BuildingBlock.HasWallpaper(Int32)
#[crate::probe::hit]
pub fn has_wallpaper_side(s: &BlockState, side: i32) -> bool {
    if side != 0 { s.wallpaper_health2 > 0.0 } else { s.wallpaper_health > 0.0 }
}

/// port: BuildingBlock.get_currentGrade — `blockDefinition.GetGrade(grade, skinID)`; `None` logs.
#[crate::probe::hit]
pub fn current_grade(world: &World, e: Entity) -> Option<&ConstructionGrade> {
    let (Some(p), Some(b)) = (world.get::<Placed>(e), world.get::<Block>(e)) else {
        tracing::warn!("blockDefinition is null");
        return None;
    };
    let g = p.construction.grade(b.grade, p.skin);
    if g.is_none() {
        tracing::warn!("currentGrade is null for {} {} {}", p.construction.path, b.grade, p.skin);
    }
    g
}

/// port: BuildingBlock.MaxHealth — `maxHealthOverride`, else the grade's.
#[crate::probe::hit]
pub fn max_health(world: &World, e: Entity) -> f32 {
    let over = world.get::<crate::combat::health_port::MaxHealthState>(e).map_or(0.0, |m| m.max_override);
    if over > 0.0 {
        return over;
    }
    // TODO(exact): vanilla null-derefs a missing grade.
    current_grade(world, e).map_or(0.0, |g| g.max_health)
}

/// port: BuildingBlock.UpdateGrade — `baseProtection = currentGrade.gradeBase.damageProtecton`.
#[crate::probe::hit]
pub fn update_grade(world: &mut World, e: Entity) {
    let asset = current_grade(world, e).map(|g| g.asset.clone());
    let prot = asset.and_then(|a| world.get_resource::<super::defs::BuildingDefs>()?.grade_asset(&a)?.damage_protection.clone());
    if let Some(mut s) = world.get_mut::<BlockState>(e) {
        s.base_protection = prot;
    }
}

/// `currentGrade.gradeBase.type`.
fn current_grade_type(world: &World, e: Entity) -> Option<i32> {
    let asset = current_grade(world, e)?.asset.clone();
    world.get_resource::<super::defs::BuildingDefs>()?.grade_asset(&asset).map(|a| a.grade)
}

/// port: BuildingBlock.SetGrade — an undefined grade logs and is ignored.
#[crate::probe::hit]
pub fn set_grade(world: &mut World, e: Entity, grade: i32) {
    let no_grades = world.get::<Placed>(e).is_none_or(|p| p.construction.grades.is_empty());
    if no_grades || grade <= GRADE_NONE || grade >= GRADE_COUNT {
        tracing::error!("Tried to set to undefined grade!");
        return;
    }
    if let Some(mut b) = world.get_mut::<Block>(e) {
        b.grade = grade;
    }
    if let Some(t) = current_grade_type(world, e)
        && let Some(mut b) = world.get_mut::<Block>(e)
    {
        b.grade = t;
    }
    update_grade(world, e);
}

/// port: BuildingBlock.PostInitShared — protection and grade from the current grade, then
/// `BaseEntity.PostInitShared` (empty server side).
#[crate::probe::hit]
pub fn post_init_shared(world: &mut World, e: Entity) {
    update_grade(world, e);
    if let Some(t) = current_grade_type(world, e)
        && let Some(mut b) = world.get_mut::<Block>(e)
    {
        b.grade = t;
    }
}

/// port: BuildingBlock.InitShared — caches the placeholder renderer/collider (`placeholder`).
// TODO(exact): BaseEntity.InitShared (base call) is not ported.
#[crate::probe::hit]
pub fn init_shared(world: &mut World, e: Entity) {
    world.entity_mut(e).insert(BlockState::default());
}

/// port: BuildingBlock.NeedsSkinChange
#[crate::probe::hit]
pub fn needs_skin_change(world: &World, e: Entity) -> bool {
    let (Some(s), Some(b), Some(p)) = (world.get::<BlockState>(e), world.get::<Block>(e), world.get::<Placed>(e)) else {
        return true;
    };
    if s.has_skin && !s.force_skin_refresh && s.last_grade == b.grade && s.last_model_state == b.model_state {
        return s.last_skin_id != p.skin;
    }
    true
}

/// port: BuildingBlock.DestroySkin
#[crate::probe::hit]
pub fn destroy_skin(s: &mut BlockState) {
    // TODO(exact): ConstructionSkin.Destroy (the skin prefab's colliders) is not modelled.
    s.has_skin = false;
}

/// port: BuildingBlock.UpdatePlaceholder
#[crate::probe::hit]
pub fn update_placeholder(s: &mut BlockState, state: bool) {
    s.placeholder = state;
}

/// port: BuildingBlock.OnSkinRefresh — empty on BuildingBlock. TODO(exact): subclass overrides.
#[crate::probe::hit]
pub fn on_skin_refresh(_world: &mut World, _e: Entity) {}

/// port: BuildingBlock.ResetState
// TODO(exact): base.ResetState (BaseEntity/DecayEntity chain) is not called.
#[crate::probe::hit]
pub fn reset_state(world: &mut World, e: Entity) {
    if let Some(mut b) = world.get_mut::<Block>(e) {
        b.model_state = 0;
        b.grade = GRADE_TWIGS;
    }
    let Some(mut s) = world.get_mut::<BlockState>(e) else { return };
    s.has_definition = false;
    s.force_skin_refresh = false;
    s.last_model_state = 0;
    s.wallpaper_id = 0;
    s.wallpaper_id2 = 0;
    s.wallpaper_health = -1.0;
    s.wallpaper_health2 = -1.0;
    s.wallpaper_rotation = 0.0;
    s.wallpaper_rotation2 = 0.0;
    s.last_grade = GRADE_NONE;
    destroy_skin(&mut s);
    update_placeholder(&mut s, true);
}

/// port: BuildingBlock.OnHealthChanged — a changed rounded health queues an update.
#[crate::probe::hit]
pub fn on_health_changed(world: &mut World, e: Entity, old: f32, new: f32) {
    crate::combat::health_port::on_health_changed(world, e, old, new);
    if rsf_farm::math::round_to_int(old) != rsf_farm::math::round_to_int(new) {
        // TODO(exact): SendNetworkUpdate(NetworkQueue.UpdateDistance), not the default queue.
        world.entity_mut(e).insert(NetworkDirty);
    }
}

/// port: BuildingBlock.Save — after `base.Save`: the `buildingBlock` message and a non-zero
/// `customColour` as `simpleUint`.
#[crate::probe::hit]
pub fn save(world: &World, e: Entity, msg: &mut ProtoEntity) {
    let (Some(b), Some(s)) = (world.get::<Block>(e), world.get::<BlockState>(e)) else { return };
    msg.building_block = Some(Box::new(ProtoBlock {
        model: b.model_state,
        grade: b.grade,
        wallpaper_id: s.wallpaper_id,
        wallpaper_id2: s.wallpaper_id2,
        wallpaper_health: s.wallpaper_health,
        wallpaper_health2: s.wallpaper_health2,
        wallpaper_rotation: s.wallpaper_rotation,
        wallpaper_rotation2: s.wallpaper_rotation2,
        ..Default::default()
    }));
    if s.custom_colour != 0 {
        msg.simple_uint = Some(Box::new(SimpleUInt { value: s.custom_colour }));
    }
}
