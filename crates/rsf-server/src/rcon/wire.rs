//! The WebRCON JSON: the client's `RCon.Command`, the server's `RCon.Response` and the
//! `Chat.ChatEntry` chat broadcasts carry. Newtonsoft writes them indented.

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;
use serde_json::value::RawValue;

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
    /// `JsonConvert.DeserializeObject<Command>`: property names in any case, missing fields
    /// default. The Identifier takes an integer or `int.TryParse`-able string (null throws); a
    /// number as Message/Name is its token text (`ReadAsString`). `None` for anything else.
    pub fn parse(json: &str, conn: i32, ip: IpAddr) -> Option<Self> {
        let obj: BTreeMap<String, &RawValue> = serde_json::from_str(json).ok()?;
        let field = |name: &str| {
            let raw = obj.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.get())?;
            Some((raw, serde_json::from_str::<Value>(raw).ok()?))
        };
        let identifier = match field("Identifier") {
            None => 0,
            Some((raw, Value::Number(_))) => rsf_vectors::cs_parse::int32(raw)?,
            Some((_, Value::String(s))) => rsf_vectors::cs_parse::int32(&s)?,
            Some(_) => return None,
        };
        let text = |name: &str| match field(name) {
            None | Some((_, Value::Null)) => Some(String::new()),
            Some((_, Value::String(s))) => Some(s),
            Some((raw, Value::Number(_) | Value::Bool(_))) => Some(raw.to_owned()),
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
