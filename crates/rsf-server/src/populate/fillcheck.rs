//! `+rsf.fillcheck <det-fill.jsonl>[,<out.tsv>]`: every vanilla SubFill sample (tools/tap FillTap) re-run
//! through ours' `SpawnDistribution::try_once` and `Population::post_sample` at the same point of ours'
//! SubFill (its k-th sample: the world then holds ours' spawns so far). Each mismatch is a row of the tsv,
//! `<out>.groups.tsv` counts them by cause. See docs/net/replay/FILLCHECK.md.

mod capture;

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::io::Write;
use std::path::{Path, PathBuf};

use bevy_ecs::prelude::*;

use crate::math::Vec3;
use crate::spawn::population::{Population, PostSample};
use crate::spawn::quadtree::Node;
use crate::spawn::distribution::TryOutcome;
use crate::spawn::{FillAt, HandlerSettings, SpawnWorld};
use capture::{Sample, Sub, Try};

/// A vanilla SubFill this far from ours' frame still pairs with it (the two clocks' frame bases).
const FRAME_SLACK: u64 = 2;

#[derive(Resource)]
pub struct FillCheck {
    subs: VecDeque<Sub>,
    /// The vanilla SubFill paired with ours' current one, and its next sample.
    cur: Option<(Sub, usize)>,
    nsub: usize,
    rows: Vec<String>,
    groups: BTreeMap<String, (u32, String)>,
    out: PathBuf,
}

/// `rsf.fillcheck`'s value: the capture and the tsv (default out/fillcheck/<capture dir>.tsv).
pub fn load(v: &Path) -> Result<FillCheck, String> {
    let v = v.to_string_lossy();
    let (input, out) = v.split_once(',').map_or((&*v, None), |(i, o)| (i, Some(o)));
    let input = Path::new(input);
    let out = out.map(PathBuf::from).unwrap_or_else(|| {
        let name = input.parent().and_then(Path::file_name).map_or("fillcheck".into(), |n| n.to_string_lossy().into_owned());
        PathBuf::from(format!("out/fillcheck/{name}.tsv"))
    });
    let subs = capture::load(input)?;
    tracing::info!("fillcheck: {} vanilla SubFill calls from {} -> {}", subs.len(), input.display(), out.display());
    Ok(FillCheck { subs, cur: None, nsub: 0, rows: Vec::new(), groups: BTreeMap::new(), out })
}

/// The [`crate::spawn::SpawnWorld::fill_check`] of the live world.
pub fn hook(cell: &RefCell<&mut World>, w: &dyn SpawnWorld, pop: &Population, handler: &HandlerSettings, at: FillAt) {
    if !cell.borrow().contains_resource::<FillCheck>() {
        return;
    }
    // out while it runs: the checks' own world reads (brains_in_sphere) borrow it mutably
    let (mut fc, frame) = {
        let mut world = cell.borrow_mut();
        let start = world.get_resource::<crate::determinism::start::StartFrame>().map_or(0, |s| s.frame);
        let frame = world.resource::<crate::sim::SimTime>().frame.saturating_sub(start);
        (world.remove_resource::<FillCheck>().expect("checked"), frame)
    };
    let who = |origin: Vec3| ours_hit(&cell.borrow(), origin, handler);
    match at {
        FillAt::Start => fc.start(frame, &pop.def.name),
        FillAt::Sample => fc.next_sample(w, &who, pop, handler),
        FillAt::End => fc.end(w, &who, pop, handler),
    }
    cell.borrow_mut().insert_resource(fc);
}

impl FillCheck {
    fn start(&mut self, frame: u64, pop: &str) {
        self.nsub += 1;
        while self.subs.front().is_some_and(|s| s.f + FRAME_SLACK < frame) {
            let s = self.subs.pop_front().expect("front");
            self.row(s.f, &s.pop, None, "sub", "SubFill", "-", format!("{} samples", s.samples.len()));
        }
        let i = self.subs.iter().position(|s| s.pop == pop && s.f.abs_diff(frame) <= FRAME_SLACK);
        self.cur = i.and_then(|i| self.subs.remove(i)).map(|s| (s, 0));
        if self.cur.is_none() {
            self.row(frame, pop, None, "sub", "-", "SubFill", String::new());
        }
    }

    fn next_sample(&mut self, w: &dyn SpawnWorld, who: Who, pop: &Population, handler: &HandlerSettings) {
        let Some((sub, k)) = self.cur.take() else { return };
        if let Some(s) = sub.samples.get(k) {
            self.check(w, who, pop, handler, &sub, k, s);
        } else if k == sub.samples.len() {
            self.row(sub.f, &sub.pop, Some((k, None)), "samples", &k.to_string(), "more", String::new());
        }
        self.cur = Some((sub, k + 1));
    }

    fn end(&mut self, w: &dyn SpawnWorld, who: Who, pop: &Population, handler: &HandlerSettings) {
        if let Some((sub, k)) = self.cur.take() {
            if k < sub.samples.len() {
                self.row(sub.f, &sub.pop, Some((k, None)), "samples", &sub.samples.len().to_string(), &k.to_string(), "the rest checked at ours' SubFill end".into());
            }
            for (i, s) in sub.samples.iter().enumerate().skip(k) {
                self.check(w, who, pop, handler, &sub, i, s);
            }
        }
        if let Err(e) = self.flush() {
            tracing::warn!("fillcheck: {}: {e}", self.out.display());
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn check(&mut self, w: &dyn SpawnWorld, who: Who, pop: &Population, handler: &HandlerSettings, sub: &Sub, k: usize, s: &Sample) {
        let def = &pop.def;
        let filter = Some((&def.filter, def.filter_cutoff));
        let node = Node { x: 0, y: 0, level: 0 };
        for (t, vt) in s.tries.iter().enumerate() {
            let ours = pop.distribution.try_once(w, handler, node, vt.x, vt.z, 0.0, filter);
            if let Some(d) = try_diff(w, who, pop, handler, vt, &ours) {
                self.row(sub.f, &sub.pop, Some((k, Some(t))), &d.kind, &d.v, &d.o, d.detail);
            }
        }
        let Some(last) = s.tries.last().filter(|_| s.ok) else { return };
        let pos = Vec3::new(last.x, placed_y(last, handler), last.z);
        let ours = pop.post_sample(w, pos);
        let v = s.verdict();
        // each filter vanilla ran on its own, so one that rejects first can't hide another
        let mut explained = false;
        for f in PostSample::FILTERS {
            // vanilla recorded it only if it ran it; ours not running it passes
            let Some(vr) = s.rejects(f, def.max_distance_from_water) else { continue };
            let or = pop.rejects(f, w, pos).unwrap_or(false);
            if vr != or {
                explained = true;
                let detail = match f {
                    PostSample::Npc => format!("ours' brains in radius {:?}", w.brains_in_sphere(pos, def.npc_radius_check_distance)),
                    PostSample::Shore => format!("distance vanilla {:?} ours {:?}", s.shore, w.coarse_distance_to_shore(pos)),
                    _ => format!("factors vanilla {:?}", s.fr),
                };
                self.row(sub.f, &sub.pop, Some((k, None)), &format!("{f:?}").to_lowercase(), &vr.to_string(), &or.to_string(), detail);
            }
        }
        if !explained && !v.split('|').any(|v| v == format!("{ours:?}")) {
            self.row(sub.f, &sub.pop, Some((k, None)), "filter", v, &format!("{ours:?}"), String::new());
        }
        if let (Some(n), PostSample::Ok) = (s.count, ours) {
            let c = pop.distribution.count_at(pos);
            if c != n {
                self.row(sub.f, &sub.pop, Some((k, None)), "count", &n.to_string(), &c.to_string(), String::new());
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn row(&mut self, f: u64, pop: &str, at: Option<(usize, Option<usize>)>, kind: &str, v: &str, o: &str, detail: String) {
        let (k, t) = at.map_or(("-".into(), "-".into()), |(k, t)| (k.to_string(), t.map_or("-".into(), |t| t.to_string())));
        let row = format!("{f}\t{}\t{pop}\t{k}\t{t}\t{kind}\t{v}\t{o}\t{detail}", self.nsub);
        let cause = match kind.trim_start_matches('~') {
            "cast" => format!("{kind}\t{}", detail.split(CAUSE_END).next().unwrap_or("")),
            "height" | "factor" | "count" => kind.to_string(),
            _ => format!("{kind}\t{v} -> {o}"),
        };
        let g = self.groups.entry(cause).or_insert((0, row.clone()));
        g.0 += 1;
        self.rows.push(row);
    }

    fn flush(&mut self) -> std::io::Result<()> {
        if let Some(d) = self.out.parent() {
            std::fs::create_dir_all(d)?;
        }
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&self.out)?;
        for r in self.rows.drain(..) {
            writeln!(f, "{r}")?;
        }
        let mut g = std::fs::File::create(self.out.with_extension("groups.tsv"))?;
        writeln!(g, "count\tcause\tfirst (f sub pop sample try kind vanilla ours detail)")?;
        let mut groups: Vec<_> = self.groups.iter().collect();
        groups.sort_by_key(|(cause, (n, _))| (cause.starts_with('~'), std::cmp::Reverse(*n)));
        for (cause, (n, first)) in groups {
            writeln!(g, "{n}\t{cause}\t{first}")?;
        }
        Ok(())
    }
}

/// Ours' placement hit's owner straight down from `origin`, as (prefab, net id) (`None`: a static or the terrain).
type Who<'a> = &'a dyn Fn(Vec3) -> (Option<u32>, Option<u64>);

/// A cast row's detail past this is per entity, not part of its cause.
const CAUSE_END: &str = "; ids ";

fn ours_hit(world: &World, origin: Vec3, handler: &HandlerSettings) -> (Option<u32>, Option<u64>) {
    let filter = rsf_physics::QueryFilter::mask(handler.placement_check_mask as i32).with_triggers();
    let phys = world.resource::<crate::physics::Physics>();
    let hit = phys.world.raycast(origin.into(), rsf_physics::v3(0.0, -1.0, 0.0), handler.placement_check_height, &filter);
    let owner = hit.map_or(0, |h| h.owner);
    let prefab = crate::building::vis::entity_of(world, owner).and_then(|e| world.get::<crate::entity::Networkable>(e)).map(|n| n.prefab_id);
    (prefab, (owner != 0).then_some(owner))
}

/// Vanilla's y for an ok try: the placement hit's, else the terrain's.
fn placed_y(t: &Try, handler: &HandlerSettings) -> f32 {
    match &t.cast {
        Some(Some(c)) if (1u32 << c.layer) & handler.placement_mask != 0 => c.y,
        _ => t.h,
    }
}

fn class(o: &TryOutcome) -> &'static str {
    match o {
        TryOutcome::BelowOrigin => "BelowOrigin",
        TryOutcome::Filter => "Filter",
        TryOutcome::Placement { .. } => "Placement",
        TryOutcome::Radius => "Radius",
        TryOutcome::Ok(_) => "Ok",
    }
}

/// Vanilla's try outcome from what it queried (SpawnDistribution.Sample's checks, in order).
fn vanilla_class(t: &Try, cutoff: f32, handler: &HandlerSettings) -> &'static str {
    match (t.fac, &t.cast, t.sphere) {
        (None, ..) => "BelowOrigin",
        (Some(f), ..) if f <= cutoff => "Filter",
        (_, Some(Some(c)), _) if (1u32 << c.layer) & handler.placement_mask == 0 => "Placement",
        (_, _, Some(true)) => "Radius",
        _ => "Ok",
    }
}

fn hit(y: f32, layer: u8) -> String {
    format!("{y}@{layer}")
}

struct Diff {
    kind: String,
    v: String,
    o: String,
    detail: String,
    /// The difference alone flips its check (a factor across the cutoff, a hit's layer in or out of the mask).
    decisive: bool,
}

fn diff(kind: &str, v: String, o: String, detail: String, decisive: bool) -> Diff {
    Diff { kind: kind.into(), v, o, detail, decisive }
}

/// The try's row: when its outcome differs, the first decisive difference (else its first, else `outcome`);
/// when it doesn't, its first difference as `~kind` (drift).
fn try_diff(w: &dyn SpawnWorld, who: Who, pop: &Population, handler: &HandlerSettings, t: &Try, ours: &TryOutcome) -> Option<Diff> {
    let mut diffs = Vec::new();
    let h = w.height(t.x, t.z);
    if h.to_bits() != t.h.to_bits() {
        diffs.push(diff("height", t.h.to_string(), h.to_string(), format!("{} {}", t.x, t.z), false));
    }
    let cutoff = pop.def.filter_cutoff;
    if let Some(vf) = t.fac {
        let of = pop.def.filter.factor_world(w.layers(), t.x, t.z);
        if of.to_bits() != vf.to_bits() {
            diffs.push(diff("factor", vf.to_string(), of.to_string(), format!("{} {}", t.x, t.z), (vf <= cutoff) != (of <= cutoff)));
        }
    }
    let mut y = h;
    if let Some(vc) = &t.cast {
        let ch = handler.placement_check_height;
        let origin = Vec3::new(t.x, h + ch, t.z);
        let oc = w.placement_cast(origin, ch, 0.0, handler.placement_check_mask);
        let same = match (vc, oc) {
            (None, None) => true,
            (Some(c), Some((oy, ol))) => c.y.to_bits() == oy.to_bits() && c.layer == ol,
            _ => false,
        };
        if !same {
            let allowed = |l: u8| (1u32 << l) & handler.placement_mask != 0;
            let decisive = vc.as_ref().is_some_and(|c| !allowed(c.layer)) != oc.is_some_and(|(_, l)| !allowed(l));
            let v = vc.as_ref().map_or("miss".into(), |c| hit(c.y, c.layer));
            let o = oc.map_or("miss".into(), |(oy, ol)| hit(oy, ol));
            let vd = vc.as_ref().map_or("-".into(), |c| format!("{} prefab {:?}", c.path, c.prefab));
            let ve = vc.as_ref().and_then(|c| c.ent);
            let (op, oe) = who(origin);
            let detail = format!("vanilla {vd} | ours prefab {op:?}{CAUSE_END}vanilla {ve:?} ours {oe:?}");
            diffs.push(diff("cast", v, o, detail, decisive));
        }
        if let Some((oy, _)) = oc {
            y = oy;
        }
    }
    if let Some(vs) = t.sphere {
        let os = w.check_sphere(Vec3::new(t.x, y, t.z), handler.radius_check_distance, handler.radius_check_mask);
        if os != vs {
            diffs.push(diff("sphere", vs.to_string(), os.to_string(), format!("{} {y} {}", t.x, t.z), true));
        }
    }
    let v = vanilla_class(t, cutoff, handler);
    if v == class(ours) {
        let mut d = diffs.into_iter().next()?;
        d.kind = format!("~{}", d.kind);
        return Some(d);
    }
    if diffs.is_empty() {
        return Some(diff("outcome", v.into(), class(ours).into(), String::new(), true));
    }
    let mut d = diffs.swap_remove(diffs.iter().position(|d| d.decisive).unwrap_or(0));
    d.detail = format!("{v}->{} {}", class(ours), d.detail);
    Some(d)
}
