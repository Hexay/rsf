//! Truth `horse.json` (tools/truth HorseDump): RidableHorse's breeds in `breedIndex` order.

use bevy_ecs::prelude::*;
use serde_json::Value;

/// Each breed's `HorseBreed.maxHealth` (a `StartHealth` multiplier), by breed index.
#[derive(Resource, Debug, Default)]
pub struct HorseBreeds {
    pub start_health: f32,
    pub max_health: Vec<f32>,
    /// `breedName.english`
    pub names: Vec<String>,
}

impl HorseBreeds {
    pub fn from_json(j: &Value) -> Self {
        let f = |v: Option<&Value>| v.and_then(Value::as_f64).map(|x| x as f32);
        let name = |b: &Value| b.get("breedName").and_then(Value::as_str).unwrap_or_default().to_owned();
        HorseBreeds {
            names: j.get("breeds").and_then(Value::as_array).into_iter().flatten().map(name).collect(),
            start_health: f(j.get("startHealth")).unwrap_or(0.0),
            max_health: j.get("breeds").and_then(Value::as_array).into_iter().flatten().map(|b| f(b.get("maxHealth")).unwrap_or(f32::NAN)).collect(),
        }
    }

    pub fn name(&self, breed: i32) -> Option<&str> {
        self.names.get(usize::try_from(breed).ok()?).map(String::as_str)
    }

    /// `ApplyBreedInternal`'s `SetMaxHealth(StartHealth() × breed.maxHealth)`.
    pub fn max_health(&self, breed: i32) -> Option<f32> {
        let m = *self.max_health.get(usize::try_from(breed).ok()?)?;
        m.is_finite().then_some(self.start_health * m)
    }
}

/// A RidableHorse record's `MaxHealth` from its saved breed (`RidableHorse.Load`'s `ApplyBreed`).
pub fn record_max_health(world: &World, prefab_id: u32, horse: Option<&rsf_proto::generated::protobuf::Horse>) -> Option<f32> {
    if !world.resource::<crate::truth::Prefabs>().get(prefab_id).is_some_and(|p| p.is("RidableHorse")) {
        return None;
    }
    world.get_resource::<HorseBreeds>()?.max_health(horse?.breed_index)
}

/// Startup: `<truth>/horse.json` (`RSF_HORSE_JSON` overrides: a staged dump); none: no breeds.
pub fn load(world: &mut World) {
    let path = std::env::var_os("RSF_HORSE_JSON").map_or_else(|| world.resource::<crate::config::ServerConfig>().truth.join("horse.json"), Into::into);
    let Ok(text) = std::fs::read_to_string(&path) else {
        tracing::debug!("horse breeds: no {}", path.display());
        return;
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(j) => {
            world.insert_resource(HorseBreeds::from_json(&j));
        }
        Err(e) => tracing::warn!("{}: {e}", path.display()),
    }
}

/// An item's `ItemModAnimalEquipment` (items.json).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AnimalEquipment {
    /// `WearableFlag` (0: none).
    pub wearable_flag: i32,
    pub hide_hair: bool,
    pub additional_inventory_slots: i32,
    pub speed_modifier: f32,
    /// `slot`: Saddle 1, SaddleDouble 2, anything else 0 (`RidableHorse.GetSaddleItemSeatCount`).
    pub saddle_seats: i32,
    /// `slot`; None: `Basic`, of which an animal wears any number.
    pub slot: Option<String>,
    pub animal_protection: Option<String>,
    pub rider_protection: Option<String>,
}

pub fn parse_equipment(components: &[serde_json::Map<String, Value>]) -> Option<AnimalEquipment> {
    let c = components.iter().find(|c| c.get("$type").and_then(Value::as_str) == Some("ItemModAnimalEquipment"))?;
    let asset = |name: &str| c.get(name).and_then(Value::as_str).map(|s| super::fields::ref_name(s).to_owned());
    Some(AnimalEquipment {
        animal_protection: asset("animalProtection"),
        rider_protection: asset("riderProtection"),
        wearable_flag: c.get("WearableFlag").and_then(Value::as_str).and_then(crate::base::flags::named).unwrap_or(0),
        hide_hair: c.get("hideHair").and_then(Value::as_bool).unwrap_or(false),
        additional_inventory_slots: c.get("additionalInventorySlots").and_then(Value::as_i64).unwrap_or(0) as i32,
        speed_modifier: c.get("speedModifier").and_then(Value::as_f64).unwrap_or(0.0) as f32,
        saddle_seats: match c.get("slot").and_then(Value::as_str) {
            Some("Saddle") => 1,
            Some("SaddleDouble") => 2,
            _ => 0,
        },
        slot: c.get("slot").and_then(Value::as_str).filter(|s| *s != "Basic").map(str::to_owned),
    })
}
