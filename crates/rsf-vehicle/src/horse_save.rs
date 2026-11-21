//! `RidableHorse`'s save/load and `HorseModifiers`' (docs/server/VEHICLES.md § Horses).

use crate::Vehicle;
use crate::horse_parts::{HorseEnv, InventoryDef, apply_breed, load_container, tow_attach, validate_towable_entity};

/// `Modifier.ModifierSource.Interaction`
pub const SOURCE_INTERACTION: i32 = 2;

/// A `Modifier` and its `ProtoBuf.Modifier` (same fields).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Modifier {
    pub ty: i32,
    pub source: i32,
    pub value: f32,
    pub duration: f32,
    pub time_remaining: f64,
}

/// port: HorseModifiers.Save(Boolean) — a disk save drops `Interaction` modifiers.
pub fn modifiers_save(env: &mut dyn HorseEnv, ent: u64, for_disk: bool) -> Vec<Modifier> {
    env.modifiers_all(ent).into_iter().filter(|m| !for_disk || m.source != SOURCE_INTERACTION).collect()
}

/// port: HorseModifiers.Load(HorseModifiers,Boolean) — `m`: the message's `modifiers` (`None`: null).
pub fn modifiers_load(env: &mut dyn HorseEnv, ent: u64, m: Option<&[Modifier]>, from_disk: bool) {
    env.modifiers_remove_all(ent);
    for x in m.unwrap_or_default() {
        if !from_disk || x.source != SOURCE_INTERACTION {
            env.modifiers_add(ent, *x);
        }
    }
}

/// `ProtoBuf.Horse` as `RidableHorse.Save` fills it (past `SaveContainer`, the engine's).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HorseSave {
    pub stamina: f32,
    pub max_stamina: f32,
    pub tow_entity_id: u64,
    pub breed_index: i32,
    pub num_storage_slots: i32,
    /// Network saves only: `(gait, equipmentSpeedMod, playerLeadingId)`.
    pub live: Option<(i32, f32, u64)>,
    pub modifiers: Option<Vec<Modifier>>,
}

/// The horse fields `Save` reads beyond [`crate::horse::Horse`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SaveFields {
    pub towing_entity_id: u64,
    pub num_storage_slots: i32,
    pub equipment_speed_mod: f32,
    pub player_leading_id: u64,
    pub has_modifiers: bool,
}

/// port: RidableHorse.Save(SaveInfo) — past `base.Save`.
pub fn horse_save(env: &mut dyn HorseEnv, v: &Vehicle, f: &SaveFields, for_disk: bool) -> HorseSave {
    env.save_container(v.id, for_disk);
    let h = &v.horse;
    HorseSave {
        stamina: h.stamina,
        max_stamina: h.max_stamina,
        tow_entity_id: f.towing_entity_id,
        breed_index: h.breed,
        num_storage_slots: f.num_storage_slots,
        live: (!for_disk).then_some((i32::from(h.gait), f.equipment_speed_mod, f.player_leading_id)),
        modifiers: f.has_modifiers.then(|| modifiers_save(env, v.id, for_disk)),
    }
}

/// `info.msg.horse` as `RidableHorse.Load` reads it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct HorseLoad {
    /// `(equipmentContainer, storageContainer)` present.
    pub containers: (bool, bool),
    pub stamina: f32,
    pub max_stamina: f32,
    pub tow_entity_id: u64,
    pub modifiers: Option<Vec<Modifier>>,
    pub breed_index: i32,
}

/// The horse's containers and the fields `Load` writes beyond [`crate::horse::Horse`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LoadTargets {
    pub equipment: Option<u64>,
    pub storage: Option<u64>,
    pub has_modifiers: bool,
}

/// port: RidableHorse.Load(LoadInfo) — past `base.Load`; `towing_entity_id`: `towingEntityId`.
#[allow(clippy::too_many_arguments)]
pub fn horse_load(env: &mut dyn HorseEnv, v: &mut Vehicle, def: &InventoryDef, t: LoadTargets, towing_entity_id: &mut u64, breed_max_healths: &[f32], from_disk: bool, msg: Option<&HorseLoad>) {
    let Some(m) = msg else {
        return;
    };
    load_container(env, def, t.equipment, t.storage, from_disk, Some(m.containers));
    v.horse.stamina = m.stamina;
    v.horse.max_stamina = m.max_stamina;
    if from_disk {
        *towing_entity_id = m.tow_entity_id;
        validate_towable_entity(env, v.id, towing_entity_id);
        tow_attach(env, v.id, towing_entity_id, None);
    }
    if t.has_modifiers {
        modifiers_load(env, v.id, m.modifiers.as_deref(), from_disk);
    }
    apply_breed(env, v, breed_max_healths, m.breed_index);
}
