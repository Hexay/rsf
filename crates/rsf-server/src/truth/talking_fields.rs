//! `NPCTalking` prefab fields: the conversations it offers (conversations.json names) and its
//! `conversationResultActions` (what an action string costs and broadcasts).

use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TalkingFields {
    /// `conversations`, as asset names (`truth::conversations::Conversations::get`).
    pub conversations: Vec<String>,
    pub result_actions: Vec<ResultAction>,
}

/// `NPCConversationResultAction`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResultAction {
    pub action: String,
    pub scrap_cost: i32,
    pub broadcast_message: String,
    pub broadcast_range: f32,
}

pub fn parse(v: &Value, chain: &[String]) -> Option<TalkingFields> {
    if !chain.iter().any(|c| c == "NPCTalking") {
        return None;
    }
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
    let list = |k: &str| v.get(k).and_then(Value::as_array).into_iter().flatten();
    Some(TalkingFields {
        conversations: list("conversations").filter_map(Value::as_str).map(str::to_owned).collect(),
        result_actions: list("conversationResultActions")
            .map(|a| ResultAction {
                action: s(a, "action"),
                scrap_cost: a.get("scrapCost").and_then(Value::as_i64).unwrap_or(0) as i32,
                broadcast_message: s(a, "broadcastMessage"),
                broadcast_range: a.get("broadcastRange").and_then(Value::as_f64).unwrap_or(0.0) as f32,
            })
            .collect(),
    })
}
