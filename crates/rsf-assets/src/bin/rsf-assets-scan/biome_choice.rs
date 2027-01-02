//! Which GameObjects a `BiomeVisuals` shows in which biome: it switches one of its four objects on and the others off.

use super::cargo_prefabs::{hex_chain, owner};
use super::npc_zones::{Link, Res, chain, pptr};
use rsf_assets::typed::GameObject;
use rsf_assets::{Resolver, SectionId, Value, behaviour};
use serde_json::{Value as Json, json};
use std::collections::HashMap;

/// In `TerrainBiome`'s bit order from 1.
const FIELDS: [&str; 4] = ["Arid", "Temperate", "Tundra", "Arctic"];

/// By GameObject: the switch's `chain`, the `biomes` (bits) that pick the object, whether it is the `default` (any
/// other biome: the first object active in the prefab) and `fixed`, the biome a switch takes wherever it stands.
pub struct Choices(HashMap<i64, Json>);

impl Choices {
    pub fn read(res: &Resolver<'_>, id: SectionId) -> Res<Self> {
        let mut out = HashMap::new();
        for b in behaviour::in_section(res, id, &["BiomeVisuals"])?.into_iter().filter(|b| b.enabled) {
            let v = behaviour::fields(res, b.at)?;
            let (_, links) = chain(res, owner(res, b.at)?)?;
            if !links.iter().skip(1).all(Link::active) {
                continue;
            }
            let mut default = None;
            let mut biomes: HashMap<i64, i32> = HashMap::new();
            for (k, field) in FIELDS.iter().enumerate() {
                let Some(go) = res.resolve(id, pptr(&v, field)?)? else { continue };
                let object = go.object.path_id;
                *biomes.entry(object).or_default() |= 1 << k;
                if default.is_none() && res.typed::<GameObject>(go)?.is_active {
                    default = Some(object);
                }
            }
            let int = |k: &str| v.get(k).and_then(Value::as_i64).ok_or_else(|| format!("no {k}"));
            let fixed = (int("OverrideBiome")? != 0).then(|| int("ToOverride")).transpose()?;
            let by_volume = !matches!(v.get("EnvironmentVolumeOverrides"), Some(Value::Array(l)) if l.is_empty());
            for (object, bits) in biomes {
                out.insert(object, json!({"chain": hex_chain(&links), "biomes": bits, "default": default == Some(object), "fixed": fixed, "byVolume": by_volume}));
            }
        }
        Ok(Self(out))
    }

    /// The choice an object hangs on, `Null` for none, and whether it is active once chosen.
    pub fn of(&self, links: &[Link]) -> Res<(Json, bool)> {
        // prefab roots ship inactive; placing one switches it on
        let active = links.iter().skip(1).all(|l| l.active() || self.0.contains_key(&l.object));
        let mut choices = links.iter().filter_map(|l| self.0.get(&l.object));
        let choice = choices.next().cloned().unwrap_or_default();
        if choices.next().is_some() || choice["byVolume"] == true {
            return Err("a choice inside a choice or by environment volume isn't read".into());
        }
        Ok((choice, active))
    }
}
