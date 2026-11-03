//! surface.json entries and the mapping of vanilla's coverage lines onto them. An RPC line names
//! the target's runtime class; the entry is the first class up its base chain (rsre's
//! `subclasses`, cached) that declares the RPC id.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::process::Command;

use serde::Deserialize;

use crate::capture::CovLine;

/// Coverage sections, as in coverage.json.
pub const RPC: &str = "rpc";
pub const CONSOLE: &str = "console";
pub const MESSAGE: &str = "message";

#[derive(Deserialize)]
struct Raw {
    build: u32,
    #[serde(default)]
    messages: Vec<RawMsg>,
    #[serde(default)]
    rpcs: Vec<RawRpc>,
    #[serde(default)]
    console: Vec<RawCon>,
}

#[derive(Deserialize)]
struct RawMsg {
    #[serde(rename = "type")]
    ty: String,
}

#[derive(Deserialize)]
struct RawRpc {
    #[serde(rename = "type")]
    ty: String,
    name: String,
    id: u32,
}

#[derive(Deserialize)]
struct RawCon {
    name: String,
    #[serde(default)]
    admin: bool,
    #[serde(default)]
    args: Vec<String>,
}

/// `(section, key)`: the bot's keys, `Type.Name` for an RPC, the full name for a command.
pub type EntryKey = (&'static str, String);

pub struct Surface {
    pub build: u32,
    /// Every entry → its group for the per-type table (declaring type, `console`/`console (admin)`,
    /// `messages`).
    pub entries: BTreeMap<EntryKey, String>,
    /// Console command → its argument types.
    pub console_args: HashMap<String, Vec<String>>,
    /// RPC id → (declaring type, entry key).
    rpc_by_id: HashMap<u32, Vec<(String, String)>>,
    parent: HashMap<String, String>,
}

impl Surface {
    pub fn load(path: &Path, hierarchy: HashMap<String, String>) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let raw: Raw =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut entries = BTreeMap::new();
        let mut rpc_by_id: HashMap<u32, Vec<(String, String)>> = HashMap::new();
        for r in raw.rpcs {
            let key = format!("{}.{}", r.ty, r.name);
            entries.insert((RPC, key.clone()), r.ty.clone());
            rpc_by_id.entry(r.id).or_default().push((r.ty, key));
        }
        let mut console_args = HashMap::new();
        for c in raw.console {
            let group = if c.admin {
                "console (admin)"
            } else {
                "console"
            };
            entries.insert((CONSOLE, c.name.clone()), group.into());
            console_args.insert(c.name, c.args);
        }
        for m in raw.messages {
            entries.insert((MESSAGE, m.ty), "messages".into());
        }
        Ok(Self {
            build: raw.build,
            entries,
            console_args,
            rpc_by_id,
            parent: hierarchy,
        })
    }

    /// The entry key of RPC `id` for a target of runtime class `ty` (the surface's spelling: the
    /// mod's names are StringPool's, lower-case).
    fn rpc_entry(&self, ty: Option<&str>, id: u32) -> Option<&str> {
        let owners = self.rpc_by_id.get(&id)?;
        let mut t = ty;
        while let Some(cur) = t {
            // Gotcha: the surface names `Rust.Ai.Gen2.LivestockAnimal`, the mod's runtime class
            // and the hierarchy `LivestockAnimal`.
            let unqualified = |t: &str| t.rsplit('.').next().unwrap_or(t).to_owned();
            if let Some((_, key)) = owners.iter().find(|o| o.0 == cur || unqualified(&o.0) == unqualified(cur)) {
                return Some(key);
            }
            t = self.parent.get(cur).map(String::as_str);
        }
        (owners.len() == 1).then(|| owners[0].1.as_str())
    }

    /// The surface entry a coverage line exercised; `None` for kick/AntiHack lines. Off-surface
    /// calls (unknown id, unknown command) get `?`-prefixed keys.
    pub fn resolve(&self, c: &CovLine) -> Option<EntryKey> {
        let name = c.name.clone().unwrap_or_default();
        match c.kind.as_str() {
            "rpc" => Some(
                match c.id.and_then(|id| self.rpc_entry(c.ty.as_deref(), id)) {
                    Some(key) => (RPC, key.to_owned()),
                    None => (RPC, format!("?{}.{name}", c.ty.as_deref().unwrap_or("?"))),
                },
            ),
            "console" => {
                let key = (CONSOLE, name.to_lowercase());
                Some(if self.entries.contains_key(&key) {
                    key
                } else {
                    (CONSOLE, format!("?{}", key.1))
                })
            }
            _ => None,
        }
    }
}

#[derive(Deserialize)]
struct SubRow {
    #[serde(rename = "Type")]
    ty: String,
    #[serde(rename = "Base")]
    base: Option<String>,
}

/// Runtime class → base class for every networkable and entity component, from
/// `rsre xref <build> subclasses …` (cached in `<root>/hierarchy-<build>.json`). Empty when rsre
/// is missing: RPC ids declared by several classes then stay unresolved (`?`).
pub fn hierarchy(rsre: &Path, build: u32, root: &Path) -> HashMap<String, String> {
    let cache = root.join(format!("hierarchy-{build}.json"));
    if let Some(h) = std::fs::read_to_string(&cache)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
    {
        return h;
    }
    let mut out = HashMap::new();
    for root_type in ["BaseNetworkable", "EntityComponentBase"] {
        // rsre targets net9; Linux installs may only carry a newer runtime.
        let rows = Command::new(rsre)
            .env("DOTNET_ROLL_FORWARD", "Major")
            .args([
                "xref",
                &build.to_string(),
                "subclasses",
                root_type,
                "--json",
            ])
            .output()
            .ok()
            .and_then(|o| serde_json::from_slice::<Vec<SubRow>>(&o.stdout).ok());
        let Some(rows) = rows else {
            eprintln!(
                "botfarm: no class hierarchy from {} (rpc owners resolve by id only)",
                rsre.display()
            );
            return HashMap::new();
        };
        out.extend(rows.into_iter().filter_map(|r| Some((r.ty, r.base?))));
    }
    if let Ok(s) = serde_json::to_string(&out) {
        _ = std::fs::write(&cache, s);
    }
    out
}
