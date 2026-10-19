//! Type-tree values as JSON: GameObjectRefs become their prefab path, entity references (lists of
//! `BaseEntity`, `EntityListScriptableObject` groups) become prefab ids.

use rsf_assets::catalog::Catalog;
use rsf_assets::{AssetRef, Located, Resolver, SectionId, Value, behaviour};
use serde_json::{Map, Value as Json, json};

pub struct Cx<'a, 'r> {
    pub res: &'r Resolver<'a>,
    pub cat: &'r Catalog<'r>,
}

impl Cx<'_, '_> {
    /// A MonoBehaviour's fields; Unity's own header fields dropped.
    pub fn fields(&self, at: Located<'_>) -> Json {
        match behaviour::fields(self.res, at) {
            Ok(v) => {
                let mut j = self.value(&v);
                if let Some(m) = j.as_object_mut() {
                    for k in ["m_GameObject", "m_Script", "m_Name", "m_EditorHideFlags"] {
                        m.remove(k);
                    }
                }
                self.entity_refs(at.section, &v, &mut j);
                j
            }
            Err(e) => json!({ "$error": e.to_string() }),
        }
    }

    fn value(&self, v: &Value<'_>) -> Json {
        match v {
            Value::Int(i) => json!(i),
            Value::Float(f) => json!(f),
            Value::Bool(b) => json!(b),
            Value::Str(s) => json!(s),
            Value::Bytes(b) => json!(b.len()),
            Value::Pptr(f, p) => json!([f, p]),
            Value::Array(a) => Json::Array(a.iter().map(|x| self.value(x)).collect()),
            Value::Map(m) if m.len() == 1 && m.contains_key("guid") => {
                let guid = m.get("guid").and_then(Value::as_str).unwrap_or("");
                json!(self.cat.manifest.path_of(guid).unwrap_or_default())
            }
            Value::Map(m) => Json::Object(
                m.iter()
                    .map(|(k, x)| (k.clone(), self.value(x)))
                    .collect::<Map<_, _>>(),
            ),
        }
    }

    /// `entityList`, `entityWhitelist`, `entityTypes` → `<key>Prefabs`; `entityGroups` →
    /// `entityGroupPrefabs`.
    fn entity_refs(&self, from: SectionId, v: &Value<'_>, out: &mut Json) {
        let Some(m) = out.as_object_mut() else {
            return;
        };
        for key in ["entityList", "entityWhitelist", "entityTypes"] {
            if let Some(list) = v.get(key).and_then(Value::as_array) {
                let ids: Vec<u32> = list
                    .iter()
                    .filter_map(|r| self.prefab_id(from, r))
                    .collect();
                m.insert(format!("{key}Prefabs"), json!(ids));
            }
        }
        if let Some(groups) = v.get("entityGroups").and_then(Value::as_array) {
            let lists: Vec<Vec<u32>> = groups
                .iter()
                .filter_map(|g| {
                    let at = self.resolve(from, g)?;
                    let so = behaviour::fields(self.res, at).ok()?;
                    let ents = so.get("entities")?.as_array()?;
                    Some(
                        ents.iter()
                            .filter_map(|r| self.prefab_id(at.section, r))
                            .collect(),
                    )
                })
                .collect();
            m.insert("entityGroupPrefabs".into(), json!(lists));
        }
    }

    fn resolve(&self, from: SectionId, r: &Value<'_>) -> Option<Located<'_>> {
        let r: AssetRef = r.as_asset_ref()?;
        self.res.resolve(from, r).ok().flatten()
    }

    fn prefab_id(&self, from: SectionId, r: &Value<'_>) -> Option<u32> {
        let at = self.resolve(from, r)?;
        let f = behaviour::fields(self.res, at).ok()?;
        f.get("prefabID")?.as_i64().map(|i| i as u32)
    }
}
