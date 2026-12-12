//! TMP_FontAsset export for the text-layout oracle: every font asset of the install as JSON,
//! generically from its type tree. Shape: docs/client/UI-PORT.md § TextMeshPro scope.

mod refs;
pub mod settings;

use crate::object::{self, Value, json};
use crate::resolve::{Library, Located, Resolver};
use crate::behaviour;
use refs::Refs;
use serde_json::Value as Json;
use std::collections::HashMap;
use std::io;
use std::path::Path;

pub const SCRIPT: &str = "TMPro.TMP_FontAsset";

/// Atlas packer state: large, and nothing in layout reads it.
const PRUNE: &[&str] = &["m_UsedGlyphRects", "m_FreeGlyphRects"];

pub struct Font<'r> {
    pub at: Located<'r>,
    pub name: String,
    /// File stem, unique in the export: a later asset with the same name gets `-2`, `-3`.
    pub stem: String,
    pub duplicate: bool,
    fields: Value<'r>,
}

impl Font<'_> {
    pub fn count(&self, path: &str) -> usize {
        self.fields.path(path).and_then(Value::as_array).map_or(0, <[_]>::len)
    }

    pub fn field(&self, path: &str) -> Option<&Value<'_>> {
        self.fields.path(path)
    }
}

/// `m_Name` lowercased, every char outside `[a-z0-9]` as `-`.
pub fn stem(name: &str) -> String {
    name.chars()
        .map(|c| c.to_ascii_lowercase())
        .map(|c| if c.is_ascii_lowercase() || c.is_ascii_digit() { c } else { '-' })
        .collect()
}

pub struct Fonts<'r, 'a> {
    pub list: Vec<Font<'r>>,
    refs: Refs<'r, 'a>,
}

impl<'r, 'a> Fonts<'r, 'a> {
    /// Every font asset in the library, in section order.
    pub fn find(res: &'r Resolver<'a>) -> io::Result<Self> {
        let mut taken: HashMap<String, usize> = HashMap::new();
        let mut list = Vec::new();
        for at in behaviour::of_script(res, SCRIPT) {
            let s = res.section(at.section)?;
            let fields = object::read_pruned(&s.data, &s.sf, at.object, PRUNE)?;
            let name = fields.get("m_Name").and_then(Value::as_str).unwrap_or_default();
            let base = stem(name);
            let n = taken.entry(base.clone()).or_insert(0);
            *n += 1;
            list.push(Font {
                at,
                name: name.to_string(),
                stem: if *n == 1 { base } else { format!("{base}-{n}") },
                duplicate: *n > 1,
                fields,
            });
        }
        let stems = list
            .iter()
            .map(|f| ((f.at.section, f.at.object.path_id), f.stem.clone()))
            .collect();
        Ok(Self { list, refs: Refs { res, stems } })
    }

    /// The font's serialized fields plus `name` and `stem`.
    pub fn export(&self, font: &Font<'_>) -> io::Result<Json> {
        let res = self.refs.res;
        let nodes = res.section(font.at.section)?.sf.nodes(font.at.object);
        let mut pptr = |r| self.refs.json(font.at.section, r);
        let mut out = json::to_json(nodes, &font.fields, &mut pptr);
        if let Json::Object(m) = &mut out {
            m.insert("name".into(), font.name.as_str().into());
            m.insert("stem".into(), font.stem.as_str().into());
        }
        Ok(out)
    }

    /// The bundle file holding the font, relative to `root`.
    pub fn bundle(&self, lib: &Library, root: &Path, font: &Font<'_>) -> String {
        let held = self.refs.res.bundle(font.at.section);
        lib.bundles()
            .iter()
            .find(|(_, b)| std::ptr::eq(b, held))
            .map(|(p, _)| p.strip_prefix(root).unwrap_or(p).to_string_lossy().replace('\\', "/"))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
