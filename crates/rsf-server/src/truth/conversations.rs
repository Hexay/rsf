//! conversations.json (tools/truth `ConversationDump`): every `ConversationData` an `NPCTalking` prefab lists, by asset
//! name, as the server walks it. Speech node index = the client's node index. No text: phrases are the client's.

use std::collections::HashMap;
use std::sync::Arc;

use bevy_ecs::prelude::Resource;
use serde::Deserialize;

use crate::Error;

pub const FILE: &str = "conversations.json";

#[derive(Resource, Debug, Clone, Default)]
pub struct Conversations(HashMap<String, Arc<ConversationData>>);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ConversationData {
    pub shortname: String,
    pub entry_guid: String,
    pub entry_resulting: String,
    pub speech: Vec<SpeechNode>,
    pub control: Vec<ControlNode>,
}

/// `MissionListNodeOptionData`s by mission id, and the node for any other mission.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MissionTargets {
    pub options: Vec<(Option<u32>, String)>,
    pub other: String,
}

impl MissionTargets {
    /// `ActionEventMissionCompletedNodeData.GetResultingNodeForMission`, and the mission list's loop.
    pub fn of(&self, mission: u32) -> &str {
        self.options.iter().find(|(m, _)| *m == Some(mission)).map_or(&self.other, |(_, node)| node)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SpeechKind {
    Speech,
    MissionList(MissionTargets),
    MissionPreview,
    SellAnimals,
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SpeechNode {
    pub guid: String,
    pub kind: SpeechKind,
    pub responses: Vec<Response>,
}

/// `ResponseNode.ActionType` with its argument.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Custom(String),
    None,
    AssignMission(Option<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    pub action: Action,
    pub resulting: String,
    pub conditions: Vec<Condition>,
}

/// `ConversationData.ConversationCondition`; `kind` is `ConditionType`'s value.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Condition {
    pub kind: i32,
    pub amount: u32,
    pub string: String,
    pub mission: Option<u32>,
    pub inverse: bool,
    pub failed: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ControlKind {
    Branch { condition: Condition, on_true: String, on_false: String },
    OtherPlayerInvoked(String),
    PlayerTooPoor(String),
    MissionCompleted(MissionTargets),
    Other,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ControlNode {
    pub guid: String,
    pub kind: ControlKind,
}

/// What `GetNodeData` finds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Node<'a> {
    Entry,
    Speech(&'a SpeechNode),
    Control(&'a ControlNode),
}

impl Conversations {
    pub fn from_json(text: &str) -> Result<Self, Error> {
        let raw: RawFile = serde_json::from_str(text).map_err(|e| format!("{FILE}: {e}"))?;
        Ok(Self(raw.conversations.into_iter().map(|(k, v)| (k, Arc::new(v.into()))).collect()))
    }

    /// The graph a prefab's `conversations` entry names (`ConversationData:<name>` or bare).
    pub fn get(&self, name: &str) -> Option<Arc<ConversationData>> {
        self.0.get(name.strip_prefix("ConversationData:").unwrap_or(name)).cloned()
    }
}

impl ConversationData {
    /// port: ConversationData.GetSpeechNodeIndex
    #[crate::probe::hit]
    pub fn speech_node_index(&self, guid: &str) -> i32 {
        self.speech.iter().position(|n| n.guid == guid).map_or(-1, |i| i as i32)
    }

    /// port: ConversationData.GetSpeechNodeData
    #[crate::probe::hit]
    pub fn speech_node(&self, index: i32) -> Option<&SpeechNode> {
        usize::try_from(index).ok().and_then(|i| self.speech.get(i))
    }

    /// port: ConversationData.GetNodeData — entry point, then speech nodes, then control nodes.
    #[crate::probe::hit]
    pub fn node(&self, guid: &str) -> Option<Node<'_>> {
        if guid.trim().is_empty() {
            return None;
        }
        if self.entry_guid == guid {
            return Some(Node::Entry);
        }
        if let Some(s) = self.speech.iter().find(|n| n.guid == guid) {
            return Some(Node::Speech(s));
        }
        self.control.iter().find(|n| n.guid == guid).map(Node::Control)
    }

    /// The speech node index of the first control node `pick` resolves (`-1` when none does).
    pub fn control_target(&self, pick: impl Fn(&ControlKind) -> Option<&str>) -> i32 {
        self.control.iter().find_map(|n| pick(&n.kind)).map_or(-1, |g| self.speech_node_index(g))
    }
}

#[derive(Deserialize)]
struct RawFile {
    conversations: HashMap<String, RawGraph>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawGraph {
    #[serde(default)]
    shortname: Option<String>,
    entry_point: Option<RawEntry>,
    #[serde(default)]
    speech_nodes: Vec<Option<RawSpeech>>,
    #[serde(default)]
    control_nodes: Vec<Option<RawControl>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawEntry {
    guid: Option<String>,
    resulting_node: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawOption {
    selected_mission: Option<u32>,
    resulting_node: String,
}

fn targets(options: Vec<RawOption>, other: Option<String>) -> MissionTargets {
    MissionTargets { options: options.into_iter().map(|o| (o.selected_mission, o.resulting_node)).collect(), other: other.unwrap_or_default() }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawSpeech {
    #[serde(rename = "$type")]
    ty: String,
    guid: Option<String>,
    #[serde(default)]
    responses: Vec<Option<RawResponse>>,
    #[serde(default)]
    resulting_node_options: Vec<RawOption>,
    default_resulting_node: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawResponse {
    action_type: String,
    action_string: Option<String>,
    action_mission: Option<String>,
    resulting_speech_node: Option<String>,
    #[serde(default)]
    conditions: Vec<Option<RawCondition>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCondition {
    condition_type: i32,
    condition_amount: u32,
    condition_string: Option<String>,
    condition_mission: Option<u32>,
    inverse: bool,
    failed_speech_node: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawControl {
    #[serde(rename = "$type")]
    ty: String,
    guid: Option<String>,
    condition: Option<RawCondition>,
    true_resulting_node: Option<String>,
    false_resulting_node: Option<String>,
    resulting_node: Option<String>,
    #[serde(default)]
    resulting_node_options: Vec<RawOption>,
}

impl From<RawCondition> for Condition {
    fn from(c: RawCondition) -> Self {
        Self {
            kind: c.condition_type,
            amount: c.condition_amount,
            string: c.condition_string.unwrap_or_default(),
            mission: c.condition_mission,
            inverse: c.inverse,
            failed: c.failed_speech_node.unwrap_or_default(),
        }
    }
}

impl From<RawResponse> for Response {
    fn from(r: RawResponse) -> Self {
        let action = match r.action_type.as_str() {
            "Custom" => Action::Custom(r.action_string.unwrap_or_default()),
            "AssignMission" => Action::AssignMission(r.action_mission),
            _ => Action::None,
        };
        Self { action, resulting: r.resulting_speech_node.unwrap_or_default(), conditions: r.conditions.into_iter().flatten().map(Into::into).collect() }
    }
}

impl From<RawSpeech> for SpeechNode {
    fn from(s: RawSpeech) -> Self {
        let kind = match s.ty.as_str() {
            "SpeechNodeData" => SpeechKind::Speech,
            "MissionListSpeechNodeData" => SpeechKind::MissionList(targets(s.resulting_node_options, s.default_resulting_node)),
            "MissionPreviewSpeechNodeData" => SpeechKind::MissionPreview,
            "SellAnimalsSpeechNodeData" => SpeechKind::SellAnimals,
            _ => SpeechKind::Other,
        };
        Self { guid: s.guid.unwrap_or_default(), kind, responses: s.responses.into_iter().flatten().map(Into::into).collect() }
    }
}

impl From<RawControl> for ControlNode {
    fn from(c: RawControl) -> Self {
        let kind = match (c.ty.as_str(), c.condition) {
            ("BranchNodeData", Some(cond)) => ControlKind::Branch {
                condition: cond.into(),
                on_true: c.true_resulting_node.unwrap_or_default(),
                on_false: c.false_resulting_node.unwrap_or_default(),
            },
            ("ActionEventOtherPlayerInvokedData", _) => ControlKind::OtherPlayerInvoked(c.resulting_node.unwrap_or_default()),
            ("ActionEventPlayerTooPoorNodeData", _) => ControlKind::PlayerTooPoor(c.resulting_node.unwrap_or_default()),
            ("ActionEventMissionCompletedNodeData", _) => ControlKind::MissionCompleted(targets(c.resulting_node_options, c.resulting_node)),
            _ => ControlKind::Other,
        };
        Self { guid: c.guid.unwrap_or_default(), kind }
    }
}

impl From<RawGraph> for ConversationData {
    fn from(g: RawGraph) -> Self {
        let (entry_guid, entry_resulting) = g.entry_point.map_or_else(Default::default, |e| (e.guid.unwrap_or_default(), e.resulting_node.unwrap_or_default()));
        Self {
            shortname: g.shortname.unwrap_or_default(),
            entry_guid,
            entry_resulting,
            speech: g.speech_nodes.into_iter().flatten().map(Into::into).collect(),
            control: g.control_nodes.into_iter().flatten().map(Into::into).collect(),
        }
    }
}
