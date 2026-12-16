//! A recorded `Chat.ChatEntry` arg (auto-property backing fields) as ours' [`ChatEntry`].

use serde_json::Value;

use super::arg::FromValue;
use crate::rcon::ChatEntry;

impl FromValue for ChatEntry {
    fn from_value(v: &Value) -> Option<Self> {
        let f = |k: &str| v.get(format!("<{k}>k__BackingField"));
        let s = |k: &str| f(k).and_then(Value::as_str).map(str::to_owned);
        Some(Self {
            channel: i32::try_from(f("Channel")?.as_i64()?).ok()?,
            message: s("Message")?,
            user_id: s("UserId")?,
            username: s("Username")?,
            color: s("Color")?,
            time: f("Time")?.as_i64()?,
        })
    }
}
