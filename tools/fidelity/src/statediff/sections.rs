//! Matching per section: globals and render settings by name, materials by (name, shader) then
//! props by name, compute by (shader, name) falling back to the name alone, objects by
//! (type, field), lights by name then type.

use super::value::{self, Tol, entry_of};
use super::{Finding, Kind};
use crate::state::{Entry, Light, Material, Props, StateFile};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub struct Ctx {
    pub tol: Tol,
    pub out: Vec<Finding>,
    pub matched: BTreeMap<String, usize>,
}

impl Ctx {
    pub fn new(tol: Tol) -> Self {
        Self {
            tol,
            out: Vec::new(),
            matched: BTreeMap::new(),
        }
    }

    fn count(&mut self, section: &str) {
        *self.matched.entry(section.into()).or_default() += 1;
    }

    /// One name present in both files.
    pub fn pair(&mut self, section: &str, key: String, a: &Entry, b: &Entry, groups: Vec<String>) {
        self.count(section);
        let o = value::compare(a, b, self.tol);
        if let Some(t) = o.type_note {
            let mut f = Finding::new(key.clone(), Kind::Type);
            f.flags.push(t);
            (f.a, f.b) = (Some(json!(a.ty)), Some(json!(b.ty)));
            self.out.push(f);
        }
        let Some(d) = o.diff else { return };
        let mut f = Finding::new(key, Kind::Value);
        (f.a, f.b) = (Some(a.value.clone()), Some(b.value.clone()));
        (f.rel, f.abs, f.flags, f.ratio, f.groups) = (d.rel, d.abs, d.flags, d.ratio, groups);
        (f.by_a, f.by_b) = (a.by.clone(), b.by.clone());
        for (side, e) in [("a", a), ("b", b)] {
            if let Some(s) = &e.space {
                f.flags.push(format!("{side} uploaded as {s}"));
            }
        }
        self.out.push(f);
    }

    pub fn only(&mut self, key: String, kind: Kind, v: Option<Value>) {
        let mut f = Finding::new(key, kind);
        match kind {
            Kind::OnlyA => f.a = v,
            _ => f.b = v,
        }
        self.out.push(f);
    }

    /// Enabled keyword sets; one finding listing each side's extras.
    pub fn keywords(&mut self, key: String, a: &[String], b: &[String]) {
        let (sa, sb): (BTreeSet<&String>, BTreeSet<&String>) = (a.iter().collect(), b.iter().collect());
        let only_a: Vec<&&String> = sa.difference(&sb).collect();
        let only_b: Vec<&&String> = sb.difference(&sa).collect();
        if only_a.is_empty() && only_b.is_empty() {
            return;
        }
        let mut f = Finding::new(key, Kind::Keywords);
        (f.a, f.b) = (Some(json!(only_a)), Some(json!(only_b)));
        self.out.push(f);
    }

    /// Name-matched props; with a `group`, each value also joins its name's group across items.
    pub fn props(&mut self, section: &str, prefix: &str, a: &Props, b: &Props, group: Option<&str>) {
        for (k, va) in a {
            let key = format!("{prefix}{k}");
            match b.get(k) {
                Some(vb) => {
                    let groups = group.map_or_else(Vec::new, |g| vec![g.to_string(), format!("{section}-prop:{k}")]);
                    self.pair(section, key, va, vb, groups);
                }
                None => self.only(key, Kind::OnlyA, Some(va.value.clone())),
            }
        }
        for (k, vb) in b.iter().filter(|(k, _)| !a.contains_key(*k)) {
            self.only(format!("{prefix}{k}"), Kind::OnlyB, Some(vb.value.clone()));
        }
    }

    /// Untyped fields (objects, render settings, lights): typed by shape.
    fn fields(&mut self, section: &str, prefix: &str, a: &BTreeMap<String, Value>, b: &BTreeMap<String, Value>) {
        let typed = |m: &BTreeMap<String, Value>| -> Props { m.iter().map(|(k, v)| (k.clone(), entry_of(v))).collect() };
        self.props(section, prefix, &typed(a), &typed(b), Some(prefix));
    }
}

pub fn compare_all(c: &mut Ctx, a: &StateFile, b: &StateFile) {
    c.props("globals", "globals.", &a.globals, &b.globals, Some("globals"));
    c.keywords("keywords".into(), &a.keywords, &b.keywords);
    materials(c, &a.materials, &b.materials);
    compute(c, &a.compute, &b.compute);
    c.fields("render_settings", "render_settings.", &a.render_settings, &b.render_settings);
    for t in a.objects.keys().chain(b.objects.keys()).collect::<BTreeSet<_>>() {
        let empty = BTreeMap::new();
        let (oa, ob) = (a.objects.get(t).unwrap_or(&empty), b.objects.get(t).unwrap_or(&empty));
        c.fields("objects", &format!("objects.{t}."), oa, ob);
    }
    lights(c, &a.lights, &b.lights);
    blocks(c, a, b);
}

/// Unity names a renderer's own copy "<name> (Instance)".
fn base_name(n: &str) -> &str {
    n.strip_suffix(" (Instance)").unwrap_or(n)
}

/// Props of `a` whose value `b` contradicts (same name, different value).
fn disagreements(a: &Material, b: &Material, tol: Tol) -> usize {
    a.props.iter().filter(|(k, va)| b.props.get(*k).is_some_and(|vb| value::compare(va, vb, tol).diff.is_some())).count()
}

fn materials(c: &mut Ctx, a: &[Material], b: &[Material]) {
    // Asset names repeat (two different "train_track" materials): every candidate is kept and the
    // one closest to the other side pairs.
    let index = |v: &[Material]| -> BTreeMap<(String, String), Vec<usize>> {
        let mut m: BTreeMap<_, Vec<usize>> = BTreeMap::new();
        for (i, x) in v.iter().enumerate() {
            m.entry((base_name(&x.name).to_string(), x.shader.clone())).or_default().push(i);
        }
        m
    };
    let (ia, ib) = (index(a), index(b));
    for (k, ca) in &ia {
        let id = format!("materials.{}|{}", k.0, k.1);
        let Some(cb) = ib.get(k) else {
            c.only(id, Kind::OnlyA, Some(json!(a[ca[0]].keywords)));
            continue;
        };
        let (i, j) = ca
            .iter()
            .flat_map(|&i| cb.iter().map(move |&j| (i, j)))
            .min_by_key(|&(i, j)| disagreements(&a[i], &b[j], c.tol))
            .unwrap_or((ca[0], cb[0]));
        let (ma, mb) = (&a[i], &b[j]);
        c.count("materials");
        c.keywords(format!("{id}.keywords"), &ma.keywords, &mb.keywords);
        if let (Some(qa), Some(qb)) = (ma.queue, mb.queue) {
            c.pair("material_props", format!("{id}.queue"), &Entry::int(qa.into()), &Entry::int(qb.into()), Vec::new());
        }
        c.props("material_props", &format!("{id}.props."), &ma.props, &mb.props, Some(&id));
    }
    for (k, cb) in ib.iter().filter(|(k, _)| !ia.contains_key(*k)) {
        c.only(format!("materials.{}|{}", k.0, k.1), Kind::OnlyB, Some(json!(b[cb[0]].keywords)));
    }
}

/// Exact (shader, name) first; a name left over on both sides then pairs with the other side's
/// closest value under any shader (producers name compute shaders differently).
fn compute(c: &mut Ctx, a: &BTreeMap<String, Props>, b: &BTreeMap<String, Props>) {
    let flat = |m: &BTreeMap<String, Props>| -> Vec<(String, String, Entry)> {
        m.iter().flat_map(|(s, p)| p.iter().map(move |(n, e)| (s.clone(), n.clone(), e.clone()))).collect()
    };
    let (fa, mut fb) = (flat(a), flat(b));
    let mut left_a = Vec::new();
    for (s, n, e) in fa {
        match fb.iter().position(|(s2, n2, _)| *s2 == s && *n2 == n) {
            Some(j) => {
                let (_, _, eb) = fb.remove(j);
                c.pair("compute", format!("compute.{s}.{n}"), &e, &eb, vec![format!("compute.{s}")]);
            }
            None => left_a.push((s, n, e)),
        }
    }
    for (s, n, e) in left_a {
        let err = |eb: &Entry| value::compare(&e, eb, c.tol).diff.map_or(0.0, |d| d.rel);
        let best = fb
            .iter()
            .enumerate()
            .filter(|(_, (_, n2, _))| *n2 == n)
            .min_by(|(_, x), (_, y)| err(&x.2).total_cmp(&err(&y.2)))
            .map(|(j, _)| j);
        match best {
            Some(j) => {
                let (s2, _, eb) = fb.remove(j);
                c.pair("compute", format!("compute.{s}~{s2}.{n}"), &e, &eb, vec![format!("compute.{s}")]);
            }
            None => c.only(format!("compute.{s}.{n}"), Kind::OnlyA, Some(e.value)),
        }
    }
    for (s, n, e) in fb {
        c.only(format!("compute.{s}.{n}"), Kind::OnlyB, Some(e.value));
    }
}

fn lights(c: &mut Ctx, a: &[Light], b: &[Light]) {
    let mut used = vec![false; b.len()];
    let mut pairs = Vec::new();
    let mut left = Vec::new();
    for (i, la) in a.iter().enumerate() {
        match b.iter().enumerate().position(|(j, lb)| !used[j] && lb.name == la.name) {
            Some(j) => {
                used[j] = true;
                pairs.push((i, j));
            }
            None => left.push(i),
        }
    }
    for i in left {
        match b.iter().enumerate().position(|(j, lb)| !used[j] && lb.ty == a[i].ty) {
            Some(j) => {
                used[j] = true;
                pairs.push((i, j));
            }
            None => c.only(format!("lights.{}", a[i].name), Kind::OnlyA, Some(json!(a[i].ty))),
        }
    }
    for (i, j) in pairs {
        let (la, lb) = (&a[i], &b[j]);
        let id = if la.name == lb.name { la.name.clone() } else { format!("{}~{}", la.name, lb.name) };
        c.count("lights");
        let mut bf = lb.fields.clone();
        if let (Some(qa), Some(qb)) = (la.fields.get("rotation").and_then(value::nums), bf.get("rotation").and_then(value::nums)) {
            let mut qb = qb;
            value::same_hemisphere(&qa, &mut qb);
            bf.insert("rotation".into(), json!(qb));
        }
        c.fields("lights", &format!("lights.{id}."), &la.fields, &bf);
    }
    for lb in b.iter().zip(&used).filter(|(_, u)| !**u).map(|(l, _)| l) {
        c.only(format!("lights.{}", lb.name), Kind::OnlyB, Some(json!(lb.ty)));
    }
}

fn blocks(c: &mut Ctx, a: &StateFile, b: &StateFile) {
    let key = |r: &str, m: &str| format!("blocks.{r}|{m}");
    for ba in &a.blocks {
        let id = key(&ba.renderer, &ba.material);
        match b.blocks.iter().find(|bb| bb.renderer == ba.renderer && bb.material == ba.material) {
            Some(bb) => c.props("blocks", &format!("{id}."), &ba.props, &bb.props, Some(&id)),
            None => c.only(id, Kind::OnlyA, None),
        }
    }
    for bb in &b.blocks {
        if !a.blocks.iter().any(|ba| ba.renderer == bb.renderer && ba.material == bb.material) {
            c.only(key(&bb.renderer, &bb.material), Kind::OnlyB, None);
        }
    }
}
