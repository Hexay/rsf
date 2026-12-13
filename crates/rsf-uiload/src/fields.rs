//! Typed reads over a component's JSON fields. What a port reads is marked; `finish` drops the rest, so the
//! map left behind is exactly the scenario's `f` and building from it again gives the same component.

use rsf_ugui::{CompId, Sprite, Texture};
use serde_json::{Map, Value as Json, json};

use crate::assets::Tables;
use crate::value::float_of;

static NO_TABLES: Tables = Tables { sprites: Vec::new(), textures: Vec::new() };

/// Per node, the class of each `Port::Ui` slot.
pub type Classes = [Vec<String>];

pub struct Fields<'a> {
    map: &'a mut Map<String, Json>,
    classes: &'a Classes,
    tables: &'a Tables,
    used: Vec<String>,
}

pub fn set<T>(to: &mut T, value: Option<T>) {
    if let Some(value) = value {
        *to = value;
    }
}

fn flag_of(v: &Json) -> Option<bool> {
    v.as_bool().or_else(|| v.as_i64().map(|i| i != 0))
}

impl<'a> Fields<'a> {
    pub fn new(map: &'a mut Map<String, Json>, classes: &'a Classes) -> Self {
        Self { map, classes, tables: &NO_TABLES, used: Vec::new() }
    }

    pub fn with_tables(mut self, tables: &'a Tables) -> Self {
        self.tables = tables;
        self
    }

    /// A sprite by its index in the prefab's table: `Some(None)` = serialized null.
    pub fn sprite(&mut self, name: &str) -> Option<Option<Sprite>> {
        let tables = self.tables;
        self.take(name, |v| Some(usize::try_from(v.as_i64()?).ok().and_then(|i| tables.sprites.get(i).cloned())))
    }

    pub fn texture(&mut self, name: &str) -> Option<Option<Texture>> {
        let tables = self.tables;
        self.take(name, |v| Some(usize::try_from(v.as_i64()?).ok().and_then(|i| tables.textures.get(i).copied())))
    }

    fn take<T>(&mut self, name: &str, read: impl FnOnce(&Json) -> Option<T>) -> Option<T> {
        let value = read(self.map.get(name)?)?;
        self.used.push(name.to_string());
        Some(value)
    }

    pub fn float(&mut self, name: &str) -> Option<f32> {
        self.take(name, float_of)
    }

    pub fn int(&mut self, name: &str) -> Option<i32> {
        self.take(name, |v| v.as_i64().and_then(|i| i32::try_from(i).ok()))
    }

    /// A type tree spells a C# bool as a byte: the JSON becomes a bool, as the oracle's loader wants it.
    pub fn flag(&mut self, name: &str) -> Option<bool> {
        let v = self.map.get_mut(name)?;
        let value = flag_of(v)?;
        *v = json!(value);
        self.used.push(name.to_string());
        Some(value)
    }

    /// An enum by its integer; a value outside `of` is left unread.
    pub fn pick<T: Copy>(&mut self, name: &str, of: &[T]) -> Option<T> {
        self.take(name, |v| of.get(usize::try_from(v.as_i64()?).ok()?).copied())
    }

    pub fn floats<const N: usize>(&mut self, name: &str, keys: [&str; N]) -> Option<[f32; N]> {
        self.take(name, |v| {
            let mut out = [0.0; N];
            for (to, key) in out.iter_mut().zip(keys) {
                *to = float_of(v.get(key)?)?;
            }
            Some(out)
        })
    }

    pub fn xy(&mut self, name: &str) -> Option<[f32; 2]> {
        self.floats(name, ["x", "y"])
    }

    pub fn color(&mut self, name: &str) -> Option<[f32; 4]> {
        self.floats(name, ["r", "g", "b", "a"])
    }

    /// x, y, width, height. A type tree names a Rect's fields so; the JSON gets the C# field names the oracle's loader sets.
    pub fn rect4(&mut self, name: &str) -> Option<[f32; 4]> {
        const FIELDS: [&str; 4] = ["m_XMin", "m_YMin", "m_Width", "m_Height"];
        if let Some(out) = self.floats(name, FIELDS) {
            return Some(out);
        }
        let keys = ["x", "y", "width", "height"];
        let out = self.floats(name, keys)?;
        let v = self.map.get_mut(name)?;
        *v = Json::Object(FIELDS.iter().zip(keys).map(|(field, key)| (field.to_string(), v[key].clone())).collect());
        Some(out)
    }

    /// left, right, top, bottom
    pub fn offset(&mut self, name: &str) -> Option<[i32; 4]> {
        self.take(name, |v| {
            let mut out = [0; 4];
            for (to, key) in out.iter_mut().zip(["left", "right", "top", "bottom"]) {
                *to = i32::try_from(v.get(key)?.as_i64()?).ok()?;
            }
            Some(out)
        })
    }

    /// A RectTransform reference: `Some(None)` = serialized null.
    pub fn rect(&mut self, name: &str) -> Option<Option<usize>> {
        self.take(name, |v| v.as_i64().map(|i| usize::try_from(i).ok()))
    }

    /// RectTransform references; with `keep_null` false the null entries leave the JSON too.
    pub fn rects(&mut self, name: &str, keep_null: bool) -> Option<Vec<Option<usize>>> {
        let list = self.map.get_mut(name)?.as_array_mut()?;
        if !keep_null {
            list.retain(|v| v.as_i64().is_some_and(|i| i >= 0));
        }
        let out = list.iter().map(|v| v.as_i64().and_then(|i| usize::try_from(i).ok())).collect();
        self.used.push(name.to_string());
        Some(out)
    }

    fn comp_of(classes: &Classes, v: &mut Json, allowed: &[&str]) -> Option<CompId> {
        let at = v.as_array().and_then(|a| Some(CompId { node: a.first()?.as_u64()? as usize, index: a.get(1)?.as_u64()? as usize }));
        let ok = at.filter(|c| classes.get(c.node).and_then(|n| n.get(c.index)).is_some_and(|class| allowed.contains(&class.as_str())));
        if ok.is_none() {
            // A target the port does not hold as that kind is null on both sides.
            *v = json!(-1);
        }
        ok
    }

    /// A component reference to one of `allowed` classes.
    pub fn comp(&mut self, name: &str, allowed: &[&str]) -> Option<Option<CompId>> {
        let v = self.map.get_mut(name)?;
        let out = Self::comp_of(self.classes, v, allowed);
        self.used.push(name.to_string());
        Some(out)
    }

    pub fn comps(&mut self, name: &str, allowed: &[&str]) -> Option<Vec<Option<CompId>>> {
        let list = self.map.get_mut(name)?.as_array_mut()?;
        let out = list.iter_mut().map(|v| Self::comp_of(self.classes, v, allowed)).collect();
        self.used.push(name.to_string());
        Some(out)
    }

    /// An inline struct, read through its own `Fields`.
    pub fn nested<T>(&mut self, name: &str, read: impl FnOnce(&mut Fields<'_>) -> T) -> Option<T> {
        let map = self.map.get_mut(name)?.as_object_mut()?;
        let mut sub = Fields { map, classes: self.classes, tables: self.tables, used: Vec::new() };
        let out = read(&mut sub);
        sub.finish();
        self.used.push(name.to_string());
        Some(out)
    }

    /// An AnimationCurve's keys as `[time, value, inSlope, outSlope]`; the JSON is left in that form.
    pub fn curve(&mut self, name: &str) -> Option<Vec<[f32; 4]>> {
        let v = self.map.get_mut(name)?;
        if let Some(keys) = v.get("m_Curve").and_then(Json::as_array) {
            *v = keys.iter().map(|k| ["time", "value", "inSlope", "outSlope"].iter().map(|f| k[*f].clone()).collect::<Json>()).collect();
        }
        let keys = v.as_array()?.iter().map(|k| Some([float_of(&k[0])?, float_of(&k[1])?, float_of(&k[2])?, float_of(&k[3])?])).collect::<Option<Vec<_>>>()?;
        self.used.push(name.to_string());
        Some(keys)
    }

    /// Marks a field the caller read itself.
    pub fn keep(&mut self, name: &str) {
        self.used.push(name.to_string());
    }

    pub fn finish(self) {
        let used = self.used;
        self.map.retain(|k, _| used.iter().any(|u| u == k));
    }
}
