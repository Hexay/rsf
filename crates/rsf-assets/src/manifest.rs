//! `Assets/manifest.asset` in `content.bundle`: asset guid -> project path and StringPool id ->
//! path, exactly (unlike `stringpool`'s heuristic scan).

use crate::assetbundle;
use crate::object::Value;
use crate::reader::bad;
use crate::section::Section;
use crate::serialized::CLASS_ASSETBUNDLE;
use crate::unityfs::Bundle;
use std::collections::BTreeMap;
use std::io;
use std::path::Path;

#[derive(Default)]
pub struct Manifest {
    /// Asset guid -> project path.
    pub guids: BTreeMap<String, String>,
    /// StringPool id -> project path.
    pub pool: BTreeMap<u32, String>,
}

impl Manifest {
    pub fn read<B: AsRef<[u8]>>(bundle: &Bundle<B>) -> io::Result<Self> {
        let node = bundle
            .nodes()
            .iter()
            .find(|n| n.is_serialized())
            .ok_or_else(|| bad("no serialized file"))?;
        let s = Section::open(bundle, node)?;
        let ab =
            s.sf.objects
                .iter()
                .find(|o| o.class_id == CLASS_ASSETBUNDLE);
        let ab = ab.ok_or_else(|| bad("bundle has no AssetBundle object"))?;
        let entries = assetbundle::read(&s.data, ab)?;
        let e = entries
            .iter()
            .find(|e| e.path.eq_ignore_ascii_case("assets/manifest.asset"));
        let e = e.ok_or_else(|| bad("bundle has no Assets/manifest.asset"))?;
        let obj = s
            .by_path_id(e.path_id)
            .ok_or_else(|| bad("manifest.asset is not in the object table"))?;
        let v = s.read(obj)?;

        let mut out = Manifest::default();
        // `prefabProperties` second so a prefab's own entry wins.
        for field in ["guidPaths", "prefabProperties"] {
            for item in v.get(field).and_then(Value::as_array).unwrap_or(&[]) {
                let guid = item.get("guid").and_then(Value::as_str);
                let name = item.get("name").and_then(Value::as_str);
                if let (Some(g), Some(name)) = (guid, name)
                    && !g.is_empty()
                {
                    out.guids.insert(g.to_string(), name.to_string());
                }
            }
        }
        for item in v
            .get("pooledStrings")
            .and_then(Value::as_array)
            .unwrap_or(&[])
        {
            let s = item.get("str").and_then(Value::as_str);
            let h = item.get("hash").and_then(Value::as_i64);
            if let (Some(s), Some(h)) = (s, h) {
                out.pool.insert(h as u32, s.to_string());
            }
        }
        Ok(out)
    }

    pub fn write(&self, guids: &Path, pool: &Path) -> io::Result<()> {
        let rows = |it: &mut dyn Iterator<Item = (String, &String)>| {
            it.map(|(k, v)| format!("{k}\t{v}\n")).collect::<String>()
        };
        std::fs::write(
            guids,
            rows(&mut self.guids.iter().map(|(k, v)| (k.clone(), v))),
        )?;
        std::fs::write(
            pool,
            rows(&mut self.pool.iter().map(|(k, v)| (k.to_string(), v))),
        )
    }

    pub fn load(guids: &Path, pool: &Path) -> io::Result<Self> {
        let read = |p: &Path| -> io::Result<Vec<(String, String)>> {
            Ok(std::fs::read_to_string(p)?
                .lines()
                .filter_map(|l| l.split_once('\t'))
                .map(|(a, b)| (a.trim().to_string(), b.trim().to_string()))
                .collect())
        };
        Ok(Manifest {
            guids: read(guids)?.into_iter().collect(),
            pool: read(pool)?
                .into_iter()
                .filter_map(|(k, v)| k.parse().ok().map(|k| (k, v)))
                .collect(),
        })
    }

    /// A guid's project path, lowercased to match an AssetBundle container key.
    pub fn path_of(&self, guid: &str) -> Option<String> {
        self.guids.get(guid).map(|p| p.to_lowercase())
    }

    /// `crate_normal` for a guid; its first 8 characters where it doesn't resolve.
    pub fn short(&self, guid: &str) -> String {
        match self.guids.get(guid) {
            Some(p) => short_name(p),
            None => guid.chars().take(8).collect(),
        }
    }
}

/// `.../crate_normal.prefab` -> `crate_normal`.
pub fn short_name(path: &str) -> String {
    path.rsplit('/')
        .next()
        .unwrap_or(path)
        .trim_end_matches(".prefab")
        .to_string()
}
