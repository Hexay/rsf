//! `Mailbox` prefab fields (entities.json): what `RPC_Submit`, the full flag and the owner's panel read.

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct MailboxFields {
    pub should_mark_as_full: bool,
    pub auto_submit_when_closed: bool,
    pub owner_panel: String,
    pub mail_drop_sound: Option<String>,
    /// `InputSlotCount`: the InputContainer's slots.
    pub input_slot_count: i32,
}

pub fn parse(v: &Value, chain: &[String]) -> Option<MailboxFields> {
    let b = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    chain.iter().any(|c| c == "Mailbox").then(|| MailboxFields {
        should_mark_as_full: b("shouldMarkAsFull"),
        auto_submit_when_closed: b("autoSubmitWhenClosed"),
        owner_panel: v.get("ownerPanel").and_then(Value::as_str).unwrap_or_default().to_owned(),
        mail_drop_sound: v.get("mailDropSound").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_owned),
        input_slot_count: v.get("InputSlotCount").and_then(Value::as_i64).unwrap_or(1) as i32,
    })
}
