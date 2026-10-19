//! English phrase table: `assets/localization/en/engine*.json` TextAssets in `content.bundle`,
//! flat `{token: text}` objects. A `Translate.Phrase`'s English text is its `token` looked up
//! here; `legacyEnglish` is a stale authoring-time copy (about 15% of item names differ).

use crate::assetbundle;
use crate::object::Value;
use crate::resolve::Resolver;
use crate::serialized::CLASS_ASSETBUNDLE;
use std::collections::HashMap;
use std::io;

/// Earlier files win.
const ENGLISH: &[&str] = &[
    "assets/localization/en/engine.json",
    "assets/localization/en/engine-generated.json",
];

#[derive(Debug, Default)]
pub struct Phrases(HashMap<String, String>);

impl Phrases {
    /// Reads the English tables from every section's AssetBundle container that lists them.
    pub fn load_english<B: AsRef<[u8]>>(res: &Resolver<'_, B>) -> io::Result<Self> {
        let mut found: Vec<(usize, String)> = Vec::new();
        for id in res.ids() {
            let s = res.section(id)?;
            for ab in
                s.sf.objects
                    .iter()
                    .filter(|o| o.class_id == CLASS_ASSETBUNDLE)
            {
                // Some containers fail to read (see `Catalog::skipped`); none of those hold these.
                let Ok(entries) = assetbundle::read(&s.data, ab) else {
                    continue;
                };
                for e in entries {
                    let Some(rank) = ENGLISH.iter().position(|p| *p == e.path) else {
                        continue;
                    };
                    if let Some(o) = res.object(id, e.path_id)? {
                        found.push((rank, text_asset(&s.read(o)?)?));
                    }
                }
            }
        }
        found.sort_by_key(|(rank, _)| std::cmp::Reverse(*rank));
        let mut out = Self::default();
        for (_, text) in found {
            out.extend_from_json(&text)?;
        }
        Ok(out)
    }

    /// Adds a flat `{token: text}` JSON object, replacing existing tokens.
    pub fn extend_from_json(&mut self, json: &str) -> io::Result<()> {
        let map: HashMap<String, serde_json::Value> =
            serde_json::from_str(json.trim_start_matches('\u{feff}')).map_err(io::Error::other)?;
        for (k, v) in map {
            if let serde_json::Value::String(s) = v {
                self.0.insert(k, s);
            }
        }
        Ok(())
    }

    pub fn get(&self, token: &str) -> Option<&str> {
        self.0.get(token).map(String::as_str)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// A `Translate.Phrase` value's English text: its token's entry, else `legacyEnglish`.
    pub fn english<'v>(&'v self, phrase: &'v Value<'_>) -> Option<&'v str> {
        phrase
            .get("token")
            .and_then(Value::as_str)
            .and_then(|t| self.get(t))
            .or_else(|| phrase.get("legacyEnglish").and_then(Value::as_str))
    }
}

fn text_asset(v: &Value<'_>) -> io::Result<String> {
    match v.get("m_Script") {
        Some(Value::Str(s)) => Ok(s.clone()),
        Some(Value::Bytes(b)) => Ok(String::from_utf8_lossy(b).into_owned()),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "TextAsset without m_Script",
        )),
    }
}
