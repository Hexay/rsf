//! A vanilla capture's runtime values per scene, from `shader-oracle runtime --json`
//! (`<run>/runtime.json`): one value per global name (the most common one over the scene's
//! identified draws), every captured register of its matrices, and the auto exposure texel.

use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

/// NaN for components the field does not have (serde writes them as null).
fn value(r: &Value) -> [f32; 4] {
    let mut v = [f32::NAN; 4];
    for (o, c) in v.iter_mut().zip(r.as_array().into_iter().flatten()) {
        *o = c.as_f64().map_or(f32::NAN, |x| x as f32);
    }
    v
}

fn list<'a>(d: &'a Value, key: &str) -> &'a [Value] {
    d.get(key).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

fn text<'a>(d: &'a Value, key: &str) -> &'a str {
    d.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// `[name, payload]` pairs (serde's tuple form).
fn pairs<'a>(d: &'a Value, key: &str) -> impl Iterator<Item = (&'a str, &'a Value)> {
    list(d, key).iter().filter_map(|p| Some((p.get(0)?.as_str()?, p.get(1)?)))
}

/// Bit-exact key, so NaN components compare equal.
fn bits(v: &[f32; 4]) -> [u32; 4] {
    v.map(f32::to_bits)
}

#[derive(Debug, Clone, Default)]
pub struct SceneValues {
    pub values: HashMap<String, [f32; 4]>,
    /// Every distinct register set of each matrix/array name, most common first.
    pub registers: HashMap<String, Vec<Vec<[f32; 4]>>>,
    /// `_AutoExposureTex` as the final post pass read it.
    pub auto_exposure: Option<f32>,
}

impl SceneValues {
    pub fn get(&self, name: &str) -> Option<[f32; 4]> {
        self.values.get(name).copied()
    }

    pub fn v3(&self, name: &str) -> Option<[f32; 3]> {
        self.get(name).map(|v| [v[0], v[1], v[2]])
    }

    pub fn x(&self, name: &str) -> Option<f32> {
        self.get(name).map(|v| v[0])
    }
}

/// Counts each value per name and keeps them most common first.
#[derive(Default)]
struct Tally<K: Eq + std::hash::Hash, V> {
    seen: HashMap<String, Vec<(K, V, usize)>>,
}

impl<K: Eq + std::hash::Hash, V> Tally<K, V> {
    fn add(&mut self, name: &str, key: K, v: V) {
        let list = self.seen.entry(name.to_string()).or_default();
        match list.iter_mut().find(|(k, _, _)| *k == key) {
            Some(e) => e.2 += 1,
            None => list.push((key, v, 1)),
        }
    }

    fn sorted(self) -> impl Iterator<Item = (String, Vec<V>)> {
        self.seen.into_iter().map(|(n, mut l)| {
            // Stable: ties keep the first draw's value.
            l.sort_by_key(|e| std::cmp::Reverse(e.2));
            (n, l.into_iter().map(|(_, v, _)| v).collect())
        })
    }
}

/// Every scene of a runtime.json.
pub fn load(path: &Path) -> Result<HashMap<String, SceneValues>, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let json: Value = serde_json::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
    type Values = Tally<[u32; 4], [f32; 4]>;
    type Registers = Tally<Vec<[u32; 4]>, Vec<[f32; 4]>>;
    let mut tallies: HashMap<String, (Values, Registers)> = HashMap::new();
    let mut out: HashMap<String, SceneValues> = HashMap::new();
    for d in json.as_array().into_iter().flatten() {
        let name = text(d, "scene");
        let (vals, regs) = tallies.entry(name.to_string()).or_default();
        for (n, r) in pairs(d, "fields") {
            let v = value(r);
            vals.add(n, bits(&v), v);
        }
        // Absent in runtime.json files written before shader-oracle kept whole matrices.
        for (n, rs) in pairs(d, "registers") {
            let v: Vec<[f32; 4]> = rs.as_array().into_iter().flatten().map(value).collect();
            regs.add(n, v.iter().map(bits).collect(), v);
        }
        let scene = out.entry(name.to_string()).or_default();
        // The last post pass that binds it: the final composite.
        let exposure = list(d, "tiny")
            .iter()
            .find(|t| text(t, "name") == "_AutoExposureTex")
            .and_then(|t| list(t, "texels").first())
            .map(|t| value(t)[0]);
        if text(d, "shader").contains("Post FX Stack")
            && let Some(e) = exposure.filter(|e| e.is_finite())
        {
            scene.auto_exposure = Some(e);
        }
    }
    for (scene, (vals, regs)) in tallies {
        let s = out.entry(scene).or_default();
        s.values = vals.sorted().filter_map(|(n, v)| Some((n, *v.first()?))).collect();
        s.registers = regs.sorted().collect();
    }
    Ok(out)
}
