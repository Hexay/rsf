//! `Facepunch.RandomUsernames`: the install's `StreamingAssets/RandomUsernames.json`, copied
//! beside the dump by `task truth` (docs/truth/TRUTH-EXTRACTOR.md).

use bevy_ecs::prelude::Resource;
use serde::Deserialize;

use crate::Error;

pub const FILE: &str = "RandomUsernames.json";

#[derive(Resource, Debug, Clone, Default)]
pub struct RandomUsernames(Vec<String>);

#[derive(Deserialize)]
struct DataFile {
    #[serde(rename = "RandomUsernames")]
    names: Vec<String>,
}

impl RandomUsernames {
    pub fn from_json(text: &str) -> Result<Self, Error> {
        let f: DataFile = serde_json::from_str(text).map_err(|e| format!("{FILE}: {e}"))?;
        Ok(Self(f.names))
    }

    /// port: RandomUsernames.Get(ulong) — "" without the file.
    #[crate::probe::hit]
    pub fn get(&self, v: u64) -> &str {
        if self.0.is_empty() {
            return "";
        }
        let v = (v % i32::MAX as u64) as usize;
        &self.0[v % self.0.len()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 76561190000000001 % int.MaxValue = 665320447; vanilla's corpse of that bot: list[778 of 5163].
    #[test]
    fn get_wraps_the_userid_into_the_list() {
        let names = RandomUsernames::from_json(r#"{"RandomUsernames": ["a", "b", "c", "d"]}"#).unwrap();
        assert_eq!(names.get(76_561_190_000_000_001), "d");
        assert_eq!(names.get(76_561_190_000_000_002), "a");
        assert_eq!(RandomUsernames::default().get(5), "");
    }
}
