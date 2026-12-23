//! Entity-by-entity comparison of two saves (or snapshot sets): matched by uid, byte-equal
//! first, else field by field over the `Debug` form, grouped by type and field path so every
//! difference class can be named. Used by the vanilla and round-trip checks.

use std::collections::{BTreeMap, HashMap};

use rsf_proto::Message;
use rsf_proto::generated::protobuf::Entity as ProtoEntity;

/// `Debug` text → `a.b.c = leaf` for every non-`None` leaf; a list's later elements are `a.b.c[1]`, `[2]`, ….
pub fn flatten(debug: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut seen = HashMap::<String, usize>::new();
    let (mut path, mut key, mut cur) = (Vec::<String>::new(), String::new(), String::new());
    let (mut quoted, mut escaped) = (false, false);
    for c in debug.chars() {
        if quoted || c == '"' {
            quoted = quoted != (c == '"' && !escaped);
            escaped = quoted && c == '\\' && !escaped;
            cur.push(c);
            continue;
        }
        match c {
            ':' => key = std::mem::take(&mut cur).trim().to_owned(),
            '{' | '[' | '(' => {
                path.push(std::mem::take(&mut key));
                cur.clear();
            }
            ',' | '}' | ']' | ')' => {
                let v = cur.trim();
                if !v.is_empty() && v != "None" {
                    let p: Vec<&str> = path
                        .iter()
                        .chain([&key])
                        .map(String::as_str)
                        .filter(|s| !s.is_empty())
                        .collect();
                    let p = p.join(".");
                    let n = seen.entry(p.clone()).or_insert(0);
                    out.insert(if *n == 0 { p } else { format!("{p}[{n}]") }, v.to_owned());
                    *n += 1;
                }
                key.clear();
                cur.clear();
                if c != ',' {
                    path.pop();
                }
            }
            _ => cur.push(c),
        }
    }
    out
}

fn uid(e: &ProtoEntity) -> u64 {
    e.base_networkable.as_ref().map_or(0, |b| b.uid.0)
}

fn prefab(e: &ProtoEntity) -> u32 {
    e.base_networkable.as_ref().map_or(0, |b| b.prefab_id)
}

/// One field that differs: `(path, a's value, b's value)`.
pub type FieldDiff = (String, Option<String>, Option<String>);

#[derive(Debug, Default)]
pub struct Report {
    pub a_count: usize,
    pub b_count: usize,
    /// uid → type, present on one side only.
    pub only_a: BTreeMap<u64, String>,
    pub only_b: BTreeMap<u64, String>,
    /// Matched records whose encodings are equal, by type.
    pub byte_equal: BTreeMap<String, usize>,
    /// Matched records that differ: `(uid, type, fields)`.
    pub differ: Vec<(u64, String, Vec<FieldDiff>)>,
    /// Whether the matched uids come in the same order on both sides.
    pub same_order: bool,
}

impl Report {
    pub fn identical(&self) -> bool {
        self.only_a.is_empty() && self.only_b.is_empty() && self.differ.is_empty() && self.same_order
    }

    /// `(type, field path)` → how many records differ there, for naming each class once.
    pub fn classes(&self) -> BTreeMap<(String, String), usize> {
        let mut out = BTreeMap::new();
        for (_, t, fields) in &self.differ {
            for (path, _, _) in fields {
                *out.entry((t.clone(), path.clone())).or_insert(0) += 1;
            }
        }
        out
    }

    /// A readable summary: counts, one-sided records by type, the difference classes with an
    /// example each.
    pub fn summary(&self) -> String {
        let mut s = format!(
            "records: a {} b {}; matched byte-equal {}; differ {}; a only {}; b only {}; same order {}\n",
            self.a_count,
            self.b_count,
            self.byte_equal.values().sum::<usize>(),
            self.differ.len(),
            self.only_a.len(),
            self.only_b.len(),
            self.same_order
        );
        fn by_type(m: &BTreeMap<u64, String>) -> BTreeMap<&str, usize> {
            let mut c: BTreeMap<&str, usize> = BTreeMap::new();
            for t in m.values() {
                *c.entry(t).or_insert(0) += 1;
            }
            c
        }
        s += &format!("a only by type: {:?}\nb only by type: {:?}\n", by_type(&self.only_a), by_type(&self.only_b));
        if self.only_a.len() + self.only_b.len() <= 20 {
            s += &format!("a only {:?}\nb only {:?}\n", self.only_a, self.only_b);
        }
        for ((t, path), n) in self.classes() {
            let ex = self
                .differ
                .iter()
                .find_map(|(u, ty, f)| {
                    (ty == &t)
                        .then(|| f.iter().find(|d| d.0 == path).map(|d| (u, d)))
                        .flatten()
                })
                .map(|(u, d)| format!("uid {u}: a {:?} b {:?}", d.1, d.2))
                .unwrap_or_default();
            s += &format!("  {t} {path}: {n} ({ex})\n");
        }
        s
    }
}

/// Compares `a` with `b` by uid; `type_of` names a prefab for grouping.
pub fn compare(a: &[ProtoEntity], b: &[ProtoEntity], type_of: impl Fn(u32) -> String) -> Report {
    let mut r = Report {
        a_count: a.len(),
        b_count: b.len(),
        ..Default::default()
    };
    let by_uid: HashMap<u64, &ProtoEntity> = b.iter().map(|e| (uid(e), e)).collect();
    let a_uids: HashMap<u64, ()> = a.iter().map(|e| (uid(e), ())).collect();
    let mut matched_a = Vec::new();
    for x in a {
        let Some(y) = by_uid.get(&uid(x)) else {
            r.only_a.insert(uid(x), type_of(prefab(x)));
            continue;
        };
        matched_a.push(uid(x));
        let t = type_of(prefab(x));
        if x.to_bytes().ok() == y.to_bytes().ok() {
            *r.byte_equal.entry(t).or_insert(0) += 1;
            continue;
        }
        let (fa, fb) = (flatten(&format!("{x:?}")), flatten(&format!("{y:?}")));
        let mut fields: Vec<FieldDiff> = fa
            .iter()
            .filter(|(k, v)| fb.get(*k) != Some(v))
            .map(|(k, v)| (k.clone(), Some(v.clone()), fb.get(k).cloned()))
            .collect();
        fields.extend(
            fb.iter()
                .filter(|(k, _)| !fa.contains_key(*k))
                .map(|(k, v)| (k.clone(), None, Some(v.clone()))),
        );
        if fields.is_empty() {
            fields.push(("<encoding>".into(), None, None));
        }
        r.differ.push((uid(x), t, fields));
    }
    for y in b {
        if !a_uids.contains_key(&uid(y)) {
            r.only_b.insert(uid(y), type_of(prefab(y)));
        }
    }
    let matched_b: Vec<u64> = b
        .iter()
        .map(uid)
        .filter(|u| a_uids.contains_key(u))
        .collect();
    r.same_order = matched_a == matched_b;
    r
}
