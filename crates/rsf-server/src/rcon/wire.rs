//! The WebRCON JSON: the client's `RCon.Command`, the server's `RCon.Response` and the
//! `Chat.ChatEntry` chat broadcasts carry. Newtonsoft writes them indented.

use std::net::IpAddr;
use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;

/// `RCon.LogType`, serialised by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum LogType {
    Generic,
    Error,
    Warning,
    Chat,
    Report,
    ClientPerf,
}

/// `RCon.Response`.
#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct Response<'a> {
    pub message: &'a str,
    pub identifier: i32,
    #[serde(rename = "Type")]
    pub kind: LogType,
    /// `null` from `RCon.Broadcast`, `""` for console output.
    pub stacktrace: Option<&'a str>,
}

impl<'a> Response<'a> {
    pub fn new(message: &'a str, identifier: i32, kind: LogType, stacktrace: Option<&'a str>) -> Self {
        Self {
            message,
            identifier,
            kind,
            stacktrace,
        }
    }

    pub fn to_json(&self) -> Arc<str> {
        serde_json::to_string_pretty(self).unwrap_or_default().into()
    }
}

/// `RCon.Command` as the listener hands it to the sim: the client's fields plus who sent it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// The listener's connection id.
    pub conn: i32,
    pub ip: IpAddr,
    pub identifier: i32,
    pub message: String,
    pub name: String,
}

impl Command {
    /// `JsonConvert.DeserializeObject<Command>`: property names in any case, a numeric string
    /// accepted as the Identifier, missing fields default. `None` for anything else.
    pub fn parse(json: &str, conn: i32, ip: IpAddr) -> Option<Self> {
        let Value::Object(obj) = serde_json::from_str::<Value>(json).ok()? else {
            return None;
        };
        let field = |name: &str| obj.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v);
        let identifier = match field("Identifier") {
            None | Some(Value::Null) => 0,
            Some(Value::Number(n)) => i32::try_from(n.as_i64()?).ok()?,
            Some(Value::String(s)) => s.trim().parse().ok()?,
            Some(_) => return None,
        };
        let text = |name: &str| match field(name) {
            None | Some(Value::Null) => Some(String::new()),
            Some(Value::String(s)) => Some(s.clone()),
            Some(v @ (Value::Number(_) | Value::Bool(_))) => Some(v.to_string()),
            Some(_) => None,
        };
        Some(Self {
            conn,
            ip,
            identifier,
            message: text("Message")?,
            name: text("Name")?,
        })
    }
}

/// `Chat.ChatEntry`; `Channel` is the enum's number.
#[derive(Debug, Serialize)]
#[serde(rename_all = "PascalCase")]
pub struct ChatEntry {
    pub channel: i32,
    pub message: String,
    pub user_id: String,
    pub username: String,
    pub color: String,
    pub time: i64,
}
