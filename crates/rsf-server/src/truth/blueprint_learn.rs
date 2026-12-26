//! How an `ItemBlueprint`, craftable or not, is learned (`blueprints.json`).

use serde::Deserialize;

use crate::Error;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Learn {
    pub researchable: bool,
    /// The component's own flag; `ItemManager.defaultBlueprints` is another list (`Blueprints::is_default`).
    pub default_blueprint: bool,
    pub additional_unlocks: Vec<i32>,
}

#[derive(Deserialize)]
pub(super) struct RawLearn {
    #[serde(rename = "isResearchable", default)]
    researchable: bool,
    #[serde(rename = "defaultBlueprint", default)]
    default_blueprint: bool,
    #[serde(rename = "additionalUnlocks", default)]
    additional_unlocks: Vec<Option<String>>,
}

impl RawLearn {
    /// `item`: an `item:<shortname>` reference's itemid.
    pub(super) fn resolve(&self, item: &impl Fn(&Option<String>) -> Result<Option<i32>, Error>) -> Result<Learn, Error> {
        let unlocks: Vec<Option<i32>> = self.additional_unlocks.iter().map(item).collect::<Result<_, _>>()?;
        Ok(Learn {
            researchable: self.researchable,
            default_blueprint: self.default_blueprint,
            additional_unlocks: unlocks.into_iter().flatten().collect(),
        })
    }
}
