//! A probe record's `v` ([`crate::probes::Rec`]): its fields in key order as a boxed slice. A
//! `BTreeMap` leaf reserves 11 entries (~600 B) and most records hold one field, so vanilla's
//! probe.jsonl took 150 MiB of a replay's peak as maps (research/speed/agent-time.md § Replay memory).

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fields(Box<[(Box<str>, Value)]>);

impl Fields {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.0.binary_search_by(|(k, _)| (**k).cmp(key)).ok().and_then(|i| self.0.get(i)).map(|(_, v)| v)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.0.iter().map(|(k, v)| (&**k, v))
    }
}

impl FromIterator<(String, Value)> for Fields {
    fn from_iter<I: IntoIterator<Item = (String, Value)>>(it: I) -> Self {
        let map: BTreeMap<String, Value> = it.into_iter().collect();
        Self(map.into_iter().map(|(k, v)| (k.into_boxed_str(), v)).collect())
    }
}

impl<'de> Deserialize<'de> for Fields {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(BTreeMap::<String, Value>::deserialize(d)?.into_iter().collect())
    }
}

impl Serialize for Fields {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(self.iter())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_serializes_and_orders_as_the_map_did() -> Result<(), String> {
        let text = r#"{"ret":1,"b":"x","a":[2,3]}"#;
        let f: Fields = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let m: BTreeMap<String, Value> = serde_json::from_str(text).map_err(|e| e.to_string())?;
        assert_eq!(serde_json::to_string(&f).map_err(|e| e.to_string())?, serde_json::to_string(&m).map_err(|e| e.to_string())?);
        assert_eq!(f.iter().map(|(k, _)| k).collect::<Vec<_>>(), m.keys().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(f.get("b"), m.get("b"));
        assert!(f.contains_key("ret") && !f.contains_key("c") && f.get("").is_none());
        assert_eq!(serde_json::to_string(&Fields::default()).map_err(|e| e.to_string())?, "{}");
        Ok(())
    }
}
