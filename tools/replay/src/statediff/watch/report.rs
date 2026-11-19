//! Paired frames compared entity by entity, field by field: the first differing field per entity,
//! the first overall, a per-field summary, and statics.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::Serialize;

use super::super::allow::Allow;
use super::super::diff::{FieldDiff, MISSING, fields};
use super::super::ids::IdMap;
use super::super::tree::{IdKind, Leaves, Val, group_path};
use super::load::{FIELD, Frame};

#[derive(Debug, Clone, Serialize)]
pub struct Hit {
    pub vanilla_f: i64,
    pub ours_f: i64,
    pub tt: f32,
    pub prefab: String,
    pub vanilla_id: u64,
    pub ours_id: u64,
    pub path: String,
    pub vanilla: Option<String>,
    pub ours: Option<String>,
    pub ulps: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct Entity {
    pub first: Hit,
    /// The other paths differing in that frame.
    pub also: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Field {
    pub prefab: String,
    pub path: String,
    pub frames: usize,
    pub max_ulps: Option<u64>,
    pub first: Hit,
}

#[derive(Debug, Default, Serialize)]
pub struct Totals {
    pub vanilla_frames: usize,
    pub ours_frames: usize,
    pub paired_frames: usize,
    pub entities: usize,
    pub differing_entities: usize,
    pub extra_entities: usize,
    pub allowed: usize,
}

#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub totals: Totals,
    pub first: Option<Hit>,
    pub entities: Vec<Entity>,
    pub fields: Vec<Field>,
    /// Per static path (`prefab` empty): frames differing and the first.
    pub statics: Vec<Field>,
}

/// Leaves differing; a recorded field (`@…`) only when both sides recorded it.
fn differing(v: &Leaves, o: &Leaves) -> Vec<FieldDiff> {
    fields(v, o).into_iter().filter(|d| !d.path.starts_with(FIELD) || (d.vanilla.is_some() && d.ours.is_some())).collect()
}

pub struct Ctx<'a> {
    pub ids: &'a IdMap,
    pub allow: &'a Allow,
    pub name: &'a dyn Fn(u32) -> String,
    /// `--skip`: path prefixes left out.
    pub skip: Vec<String>,
}

fn hit(v: &Frame, o: &Frame, prefab: &str, ids: (u64, u64), d: &FieldDiff) -> Hit {
    Hit {
        vanilla_f: v.f,
        ours_f: o.f,
        tt: v.tt,
        prefab: prefab.to_owned(),
        vanilla_id: ids.0,
        ours_id: ids.1,
        path: d.path.clone(),
        vanilla: d.vanilla.as_ref().map(Val::show),
        ours: d.ours.as_ref().map(Val::show),
        ulps: d.ulps,
    }
}

/// The diffs of vanilla entity `vid` in one paired frame (allow-listed ones dropped), with its prefab.
pub fn frame_diffs(c: &Ctx, v: &Frame, o: &Frame, vid: u64) -> Option<(String, u64, Vec<FieldDiff>, usize)> {
    let ve = v.ents.get(&vid)?;
    let oid = c.ids.get(IdKind::Net, vid).unwrap_or(vid);
    let prefab = (c.name)(ve.pid);
    let all = match o.ents.get(&oid) {
        Some(oe) => differing(&c.ids.translate(&ve.leaves), &oe.leaves),
        None => vec![FieldDiff { path: MISSING.into(), vanilla: None, ours: None, ulps: None }],
    };
    let all: Vec<FieldDiff> = all.into_iter().filter(|d| !c.skip.iter().any(|p| d.path.starts_with(p.as_str()))).collect();
    let n = all.len();
    let kept: Vec<FieldDiff> = all.into_iter().filter(|d| c.allow.reason(&prefab, &prefab, &group_path(&d.path), d.ulps).is_none()).collect();
    let allowed = n - kept.len();
    Some((prefab, oid, kept, allowed))
}

pub fn report(c: &Ctx, van: &[Frame], ours: &[Frame], pairs: &[(usize, usize)]) -> Report {
    let mut t = Totals { vanilla_frames: van.len(), ours_frames: ours.len(), paired_frames: pairs.len(), ..Totals::default() };
    let mut ents: BTreeMap<u64, Entity> = BTreeMap::new();
    let mut fsum: BTreeMap<(String, String), Field> = BTreeMap::new();
    let mut statics: BTreeMap<String, Field> = BTreeMap::new();
    let (mut seen, mut mapped, mut ours_ids) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    let mut first: Option<Hit> = None;
    for &(i, j) in pairs {
        let (v, o) = (&van[i], &ours[j]);
        ours_ids.extend(o.ents.keys().copied());
        for &vid in v.ents.keys() {
            seen.insert(vid);
            let Some((prefab, oid, diffs, allowed)) = frame_diffs(c, v, o, vid) else { continue };
            mapped.insert(oid);
            t.allowed += allowed;
            for d in &diffs {
                let h = hit(v, o, &prefab, (vid, oid), d);
                let key = (prefab.clone(), group_path(&d.path));
                let s = fsum.entry(key.clone()).or_insert_with(|| Field { prefab: key.0, path: key.1, frames: 0, max_ulps: None, first: h.clone() });
                s.frames += 1;
                s.max_ulps = s.max_ulps.max(d.ulps);
            }
            if let Some(d) = diffs.first()
                && !ents.contains_key(&vid)
            {
                let h = hit(v, o, &prefab, (vid, oid), d);
                first.get_or_insert_with(|| h.clone());
                ents.insert(vid, Entity { first: h, also: diffs[1..].iter().map(|d| d.path.clone()).collect() });
            }
        }
        for d in differing(&v.statics, &o.statics) {
            let s = statics.entry(d.path.clone()).or_insert_with(|| Field { prefab: String::new(), path: d.path.clone(), frames: 0, max_ulps: None, first: hit(v, o, "", (0, 0), &d) });
            s.frames += 1;
            s.max_ulps = s.max_ulps.max(d.ulps);
        }
    }
    t.entities = seen.len();
    t.differing_entities = ents.len();
    t.extra_entities = ours_ids.difference(&mapped).count();
    let mut fields: Vec<Field> = fsum.into_values().collect();
    fields.sort_by(|a, b| b.frames.cmp(&a.frames).then_with(|| (&a.prefab, &a.path).cmp(&(&b.prefab, &b.path))));
    let mut entities: Vec<Entity> = ents.into_values().collect();
    entities.sort_by(|a, b| a.first.tt.total_cmp(&b.first.tt).then(a.first.vanilla_id.cmp(&b.first.vanilla_id)));
    Report { totals: t, first, entities, fields, statics: statics.into_values().collect() }
}

pub fn line(h: &Hit) -> String {
    let ulps = h.ulps.map(|u| format!(" ({u} ulps)")).unwrap_or_default();
    let who = if h.prefab.is_empty() { String::new() } else { format!("{} {}→{} ", h.prefab, h.vanilla_id, h.ours_id) };
    format!(
        "f{}/{} tt {:.4} {who}{}: vanilla {} ours {}{ulps}",
        h.vanilla_f,
        h.ours_f,
        h.tt,
        h.path,
        h.vanilla.as_deref().unwrap_or("-"),
        h.ours.as_deref().unwrap_or("-")
    )
}

impl Report {
    pub fn text(&self, top: usize) -> String {
        let t = &self.totals;
        let mut s = format!(
            "== watch: frames vanilla {} ours {} paired {}; entities {} ({} differ, {} ours-only); allow-listed diffs {}\n",
            t.vanilla_frames, t.ours_frames, t.paired_frames, t.entities, t.differing_entities, t.extra_entities, t.allowed
        );
        match &self.first {
            Some(h) => _ = writeln!(s, "first: {}", line(h)),
            None => s.push_str("first: none (every paired frame equal)\n"),
        }
        if !self.entities.is_empty() {
            s.push_str("-- first differing field per entity (f vanilla/ours)\n");
        }
        for e in self.entities.iter().take(top) {
            let also = if e.also.is_empty() { String::new() } else { format!(" [+{}: {}]", e.also.len(), e.also.iter().take(4).cloned().collect::<Vec<_>>().join(", ")) };
            _ = writeln!(s, "  {}{also}", line(&e.first));
        }
        if !self.fields.is_empty() {
            s.push_str("-- per field: frames differing, max ulps, first\n");
        }
        for f in self.fields.iter().take(top) {
            let ulps = f.max_ulps.map(|u| format!(" max {u} ulps")).unwrap_or_default();
            _ = writeln!(s, "  {} {}: {} frames{ulps}, first f{} {}", f.prefab, f.path, f.frames, f.first.vanilla_f, f.first.vanilla_id);
        }
        for f in &self.statics {
            _ = writeln!(s, "static {} ({} frames differ; --static {} --series diff)", line(&f.first), f.frames, f.path.trim_start_matches(FIELD));
        }
        s
    }
}
