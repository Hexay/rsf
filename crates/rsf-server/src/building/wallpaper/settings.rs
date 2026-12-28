//! `WallpaperSettings` (wallpaper.json, `tools/truth/src/WallpaperDump.cs`): which block side takes
//! which paper, and the price.

use std::path::Path;

use rsf_physics::{Vec3, v3};
use serde_json::Value as Json;

use crate::Error;
use crate::building::defs::Cost;
use crate::building::json::{f32_of, i32_of, str_of};

const FILE: &str = "wallpaper.json";

/// The paper items' skins with `ItemSkin.UnlockedByDefault`, by category (build 26139947's bundles, `rsf-assets-scan
/// --behaviour ItemSkin`; not in the truth dump). None has a workshop id: `FindSkin` gives the skin's own.
const FREE_SKINS: [(&str, [i32; 3]); 3] =
    [("Wall", [10_242, 10_243, 10_246]), ("Floor", [10_372, 10_384, 10_386]), ("Ceiling", [10_388, 10_401, 10_406])];

/// port: PlayerBlueprints.CheckSkinOwnership for a paper's skin. TODO(exact): what a player's Steam inventory
/// owns (`SteamInventory.Items`, `UnlockedViaSteamItem`) and a developer's `client.skins_access`.
#[crate::probe::hit]
pub fn check_skin_ownership(skin: i32) -> bool {
    FREE_SKINS.iter().any(|(_, ids)| ids.contains(&skin))
}

/// `WallpaperSettings.WallpaperSetting` with its category.
#[derive(Debug, Clone)]
pub struct Setting {
    /// `Wall`, `Floor` or `Ceiling`.
    pub category: String,
    pub block: u32,
    /// `side`: bit 0 the soft side (0), bit 1 the hard side (1); -1 both.
    pub sides: i32,
    pub construction: u32,
    /// `Construction.deployOffset.localPosition`, zero without one.
    pub deploy_offset: Vec3,
}

/// Empty without the dump: no block takes paper then.
#[derive(Debug, Clone, Default)]
pub struct WallpaperSettings {
    /// Walls, ceilings, floorings: `GetMatchingSetting`'s search order.
    pub settings: Vec<Setting>,
    pub price: Option<Cost>,
}

impl WallpaperSettings {
    pub fn load(truth: &Path) -> Result<Self, Error> {
        let p = truth.join(FILE);
        if !p.exists() {
            tracing::warn!("{} missing (task truth): no wallpaper can be placed", p.display());
            return Ok(Self::default());
        }
        Self::from_json(&std::fs::read_to_string(&p)?)
    }

    pub fn from_json(text: &str) -> Result<Self, Error> {
        let j: Json = serde_json::from_str(text).map_err(|e| format!("{FILE}: {e}"))?;
        let id = |s: &Json, key: &str| -> Result<u32, Error> {
            let v = s[key].as_u64().and_then(|v| u32::try_from(v).ok());
            v.ok_or_else(|| format!("{FILE}: {} has no {key}", str_of(s, "block")).into())
        };
        let offset = |s: &Json| {
            let at = |i: usize| s["deployOffset"][i].as_f64().unwrap_or(0.0) as f32;
            v3(at(0), at(1), at(2))
        };
        let settings = j["settings"].as_array().into_iter().flatten().map(|s| {
            Ok(Setting {
                category: str_of(s, "category"),
                block: id(s, "blockPrefabId")?,
                sides: i32_of(s, "side"),
                construction: id(s, "constructionId")?,
                deploy_offset: offset(s),
            })
        });
        Ok(Self {
            settings: settings.collect::<Result<_, Error>>()?,
            price: Some(Cost { itemid: i32_of(&j, "priceItemId"), amount: f32_of(&j, "priceAmount") }),
        })
    }

    /// port: WallpaperSettings.GetMatchingSetting
    #[crate::probe::hit]
    pub fn matching(&self, block: u32, side: usize) -> Option<&Setting> {
        self.settings.iter().find(|s| s.block == block && s.sides & (1 << side) != 0)
    }

    /// `ItemDefinition.FindSkin` on the item of the block side's category: 0 for another item's skin.
    pub fn find_skin(&self, block: u32, side: usize, skin: i32) -> u64 {
        let category = self.matching(block, side).map(|s| s.category.as_str());
        let listed = FREE_SKINS.iter().any(|(c, ids)| Some(*c) == category && ids.contains(&skin));
        if listed { u64::from(skin.unsigned_abs()) } else { 0 }
    }

    /// port: WallpaperSettings.GetDeployable — side 0's, for either side.
    #[crate::probe::hit]
    pub fn deployable(&self, block: u32) -> Option<u32> {
        self.matching(block, 0).map(|s| s.construction)
    }
}

/// port: WallpaperSettings.GetSideThatMustBeInside
#[crate::probe::hit]
pub fn side_that_must_be_inside(prefab_name: &str) -> Option<usize> {
    (prefab_name.contains("floor") || prefab_name.contains("wall")).then_some(1)
}
