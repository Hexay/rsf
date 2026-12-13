//! The server's client-bound RPC surface: every `BaseEntity.ClientRPC` call site of the server
//! build, read from its DLLs by `rsre xref <build> clientrpcs --json` (docs/client/MESSAGES.md
//! § Census). Names, hashes and write names only.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

use super::layout::Kind;

pub const BUILD: &str = "26139947";
const JSON: &str = include_str!("../../../../data/client-rpc/26139947/clientrpcs.json");
/// The census's name for a call whose RPC name is not a literal at the call site.
const RUN_TIME_NAME: &str = "?";

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Row {
    name: String,
    hash: u32,
    args: Vec<String>,
    callers: Vec<String>,
}

/// One argument layout a name is sent with, and the server methods that send it so.
#[derive(Debug, Clone, PartialEq)]
pub struct Sent {
    pub layout: Vec<Kind>,
    pub callers: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Named {
    /// `StringPool.Get(name)`: the wire id.
    pub id: u32,
    pub name: String,
    pub sent: Vec<Sent>,
}

impl Named {
    pub fn callers(&self) -> impl Iterator<Item = &str> {
        self.sent.iter().flat_map(|s| s.callers.iter().map(String::as_str))
    }
}

#[derive(Debug, Default)]
pub struct Census {
    by_id: HashMap<u32, Named>,
    ids: HashMap<String, u32>,
    /// Layouts sent under a name built at run time.
    pub unnamed: Vec<Sent>,
}

impl Census {
    fn parse(json: &str) -> Self {
        let mut census = Self::default();
        for row in serde_json::from_str::<Vec<Row>>(json).unwrap_or_default() {
            let sent = Sent { layout: row.args.iter().map(|a| Kind::parse(a)).collect(), callers: row.callers };
            if row.name == RUN_TIME_NAME {
                census.unnamed.push(sent);
                continue;
            }
            census.ids.insert(row.name.to_lowercase(), row.hash);
            census
                .by_id
                .entry(row.hash)
                .or_insert_with(|| Named { id: row.hash, name: row.name, sent: Vec::new() })
                .sent
                .push(sent);
        }
        census
    }

    pub fn get(&self, id: u32) -> Option<&Named> {
        self.by_id.get(&id)
    }

    /// Case-insensitive, as `StringPool` hashes the lowercased name.
    pub fn by_name(&self, name: &str) -> Option<&Named> {
        self.ids.get(&name.to_lowercase()).and_then(|id| self.by_id.get(id))
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    /// Every name, in name order.
    pub fn names(&self) -> Vec<&Named> {
        let mut all: Vec<&Named> = self.by_id.values().collect();
        all.sort_by_key(|n| n.name.to_lowercase());
        all
    }
}

pub fn census() -> &'static Census {
    static CENSUS: OnceLock<Census> = OnceLock::new();
    CENSUS.get_or_init(|| Census::parse(JSON))
}
