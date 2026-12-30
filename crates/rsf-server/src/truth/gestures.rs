//! `GestureCollection` and its `GestureConfig`s (scriptables.json): what the server reads of them.

use std::sync::Arc;

use serde_json::{Map, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Animation {
    OneShot,
    Loop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Player,
    Npc,
    Cinematic,
}

/// `GestureActionType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    None,
    ShowNameTag,
    DanceAchievement,
    Surrender,
    RockPaperScissors,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GestureConfig {
    pub id: u32,
    pub convar_name: String,
    pub duration: f32,
    pub animation: Animation,
    pub kind: Kind,
    pub action: Action,
    /// `playerModelLayer == FullBody`, else `UpperBody`.
    pub full_body: bool,
    pub hide_in_wheel: bool,
    pub can_duck: bool,
    pub multiplayer: bool,
    pub force_unlock: bool,
    pub dlc_item: Option<String>,
    pub inventory_item: Option<String>,
}

impl GestureConfig {
    pub fn parse(o: &Map<String, Value>) -> Option<Self> {
        let text = |k: &str| o.get(k).and_then(Value::as_str);
        let on = |k: &str| o.get(k).and_then(Value::as_bool);
        Some(Self {
            id: u32::try_from(o.get("gestureId")?.as_u64()?).ok()?,
            convar_name: text("convarName").unwrap_or_default().to_owned(),
            duration: o.get("duration")?.as_f64()? as f32,
            animation: match text("animationType")? {
                "OneShot" => Animation::OneShot,
                "Loop" => Animation::Loop,
                _ => return None,
            },
            kind: match text("gestureType")? {
                "Player" => Kind::Player,
                "NPC" => Kind::Npc,
                "Cinematic" => Kind::Cinematic,
                _ => return None,
            },
            action: match text("actionType")? {
                "None" => Action::None,
                "ShowNameTag" => Action::ShowNameTag,
                "DanceAchievement" => Action::DanceAchievement,
                "Surrender" => Action::Surrender,
                "RockPaperScissors" => Action::RockPaperScissors,
                _ => return None,
            },
            full_body: match text("playerModelLayer")? {
                "FullBody" => true,
                "UpperBody" => false,
                _ => return None,
            },
            hide_in_wheel: on("hideInWheel")?,
            can_duck: on("canDuckDuringGesture")?,
            multiplayer: on("hasMultiplayerInteraction")?,
            force_unlock: on("forceUnlock")?,
            dlc_item: text("dlcItem").map(str::to_owned),
            inventory_item: text("inventoryItem").map(str::to_owned),
        })
    }
}

#[derive(Debug, Clone, Default)]
pub struct GestureCollection(Vec<Arc<GestureConfig>>);

impl GestureCollection {
    /// `AllGestures`, each reference looked up with `get`; empty without the collection.
    pub fn parse<'a>(get: impl Fn(&str) -> Option<&'a Map<String, Value>>) -> Result<Self, String> {
        let Some(all) = get("GestureCollection:GestureCollection").and_then(|c| c.get("AllGestures")?.as_array()) else {
            return Ok(Self::default());
        };
        all.iter()
            .map(|r| {
                let parsed = r.as_str().and_then(&get).and_then(GestureConfig::parse);
                parsed.map(Arc::new).ok_or_else(|| format!("GestureCollection: no readable GestureConfig {r}"))
            })
            .collect::<Result<_, _>>()
            .map(Self)
    }

    /// port: GestureCollection.IdToGesture
    #[crate::probe::hit]
    pub fn id_to_gesture(&self, id: u32) -> Option<&Arc<GestureConfig>> {
        self.0.iter().find(|g| g.id == id)
    }

    /// port: GestureCollection.GestureConvarNameToGesture
    #[crate::probe::hit]
    pub fn convar_name_to_gesture(&self, name: &str) -> Option<&Arc<GestureConfig>> {
        self.0.iter().find(|g| g.convar_name == name)
    }
}
