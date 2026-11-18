//! IndustrialStorageAdaptor's Name sort keys: `Translate.GetServerTranslation(displayName.token,
//! translateLanguage)` compared InvariantCultureIgnoreCase. Truth translations.json carries each
//! item's place in that order per server language (`rank`: equal texts share one, "" is 0), so
//! the comparison is vanilla's own collation (docs/server/DEPLOYABLES.md § Industrial).

use std::collections::HashMap;

use bevy_ecs::prelude::*;

use crate::item::{Item, bp_target};
use crate::truth::ItemDefinitions;

/// translations.json's ranks by language, then shortname; `None`: no file (Name sort off).
#[derive(Resource, Debug, Default)]
pub struct ServerTranslations(Option<HashMap<String, HashMap<String, i32>>>);

fn load(world: &World) -> ServerTranslations {
    let path = world.resource::<crate::config::ServerConfig>().truth.join("translations.json");
    let parsed = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    let rank = parsed.as_ref().and_then(|v| v.get("rank")?.as_object()).map(|langs| {
        langs
            .iter()
            .map(|(lang, m)| {
                let m = m.as_object().map(|m| m.iter().filter_map(|(k, r)| Some((k.clone(), r.as_i64()? as i32))).collect()).unwrap_or_default();
                (lang.clone(), m)
            })
            .collect()
    });
    if rank.is_none() {
        tracing::warn!("storage adaptor name sort off: {} missing (task truth)", path.display());
    }
    ServerTranslations(rank)
}

/// port: Translate.ValidateServerLanguage — a listed language, else "en".
#[crate::probe::hit]
fn validate_server_language<'a>(ranks: &'a HashMap<String, HashMap<String, i32>>, lang: &str) -> Option<&'a HashMap<String, i32>> {
    ranks.get(lang).or_else(|| ranks.get("en"))
}

/// port: NameComparer.GetStringForItem — the blueprint target's name for a blueprint; as its rank.
#[crate::probe::hit]
fn rank_of(ranks: &HashMap<String, i32>, defs: &ItemDefinitions, i: &Item) -> i32 {
    let id = match bp_target(i) {
        0 => i.itemid,
        t => t,
    };
    defs.get(id).and_then(|d| ranks.get(&d.shortname)).copied().unwrap_or(0)
}

/// Each item's Name sort key in `language`, `None` without translations.json.
pub fn keys(world: &mut World, items: &[Item], language: &str) -> Option<Vec<i32>> {
    if !world.contains_resource::<ServerTranslations>() {
        let t = load(world);
        world.insert_resource(t);
    }
    let ranks = validate_server_language(world.resource::<ServerTranslations>().0.as_ref()?, language)?;
    let defs = world.resource::<ItemDefinitions>();
    Some(items.iter().map(|i| rank_of(ranks, defs, i)).collect())
}
