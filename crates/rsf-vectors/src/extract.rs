//! probe.jsonl → `<out>/<Type.Method>.jsonl`. Records arrive in exit order, so a call's probed
//! callees are the records one level deeper written since the previous record at its depth.
//! `post` is stored as a diff: only nodes with a changed field (just those fields), new nodes whole,
//! changed statics, and the Random state when it moved.

use std::collections::{BTreeMap, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;

use serde_json::{Map, Value};

use crate::around::Around;
use crate::client_info::ClientInfo;
use crate::format::{Call, MapId, Node, Snap, Vector};

#[derive(Default)]
pub struct Options {
    /// Vectors kept per fn.
    pub cap: usize,
    /// Vectors kept per (fn, `this` type, outcome shape).
    pub per_shape: usize,
    /// The map of records that don't name theirs.
    pub map: Option<MapId>,
    /// Fill [`Vector::around`].
    pub around: bool,
}

#[derive(Default)]
pub struct Summary {
    pub records: usize,
    pub vectors: usize,
    /// fn → (seen, kept).
    pub per_fn: BTreeMap<String, (usize, usize)>,
}

struct Pending {
    call: Call,
    skip: bool,
    seq: Option<u64>,
}

/// The record's callees: the deeper records that began after it (seq is taken at entry), minus
/// the probed getters its snapshots ran. The tap decrements depth before the post walk, so that
/// walk's calls exit at the record's depth, after it began and before it is written: dropped, and
/// they must not take its callees. The pre walk's run one deeper, right after entry: as many as
/// the post walk's (same nodes and getters), dropped when they lead with the same fns.
/// One depth's records end in seq order, so both are the list's tail (a call can have 400k callees).
fn take_kids(pending: &mut [Vec<Pending>], depth: usize, seq: Option<u64>) -> Vec<Pending> {
    let Some(s) = seq else { return std::mem::take(&mut pending[depth + 1]) };
    let post_walk = split_tail(&mut pending[depth], |p| p.seq.is_some_and(|q| q > s));
    let mut kids = split_tail(&mut pending[depth + 1], |p| p.seq.is_none_or(|q| q > s));
    let pre_walk = kids
        .iter()
        .zip(&post_walk)
        .enumerate()
        .take_while(|(i, (k, w))| k.seq == Some(s + 1 + *i as u64) && k.call.f == w.call.f)
        .count();
    kids.drain(..pre_walk);
    kids
}

fn split_tail(list: &mut Vec<Pending>, f: impl Fn(&Pending) -> bool) -> Vec<Pending> {
    let keep = list.iter().rposition(|p| !f(p)).map_or(0, |i| i + 1);
    list.split_off(keep)
}

pub fn extract(probe: &Path, out: &Path, opt: &Options) -> Result<Summary, String> {
    let file = std::fs::File::open(probe).map_err(|e| format!("{}: {e}", probe.display()))?;
    let run = probe.parent().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let clients = ClientInfo::load(&probe.with_file_name("tap.jsonl"))?;
    let around = if opt.around { Around::load(&probe.with_file_name("tap.jsonl"))? } else { None };
    let mut pending: Vec<Vec<Pending>> = Vec::new();
    let mut kept: BTreeMap<String, Vec<Vector>> = BTreeMap::new();
    let mut shapes: HashMap<(String, String), usize> = HashMap::new();
    let mut sum = Summary::default();
    for line in BufReader::new(file).lines() {
        let line = line.map_err(|e| e.to_string())?;
        let Ok(rec) = serde_json::from_str::<Value>(&line) else { continue };
        if rec.get("capped").is_some() {
            continue;
        }
        sum.records += 1;
        let depth = rec.get("depth").and_then(Value::as_u64).unwrap_or(0) as usize;
        if pending.len() <= depth + 1 {
            pending.resize_with(depth + 2, Vec::new);
        }
        let seq = rec.get("seq").and_then(Value::as_u64);
        let kids = take_kids(&mut pending, depth, seq);
        let f = rec.get("fn").and_then(Value::as_str).unwrap_or("").to_string();
        let skip = rec.get("skip").is_some();
        let ent = rec.get("ent").and_then(Value::as_u64);
        let mut args = rec.get("v").and_then(Value::as_object).cloned().unwrap_or_default();
        let ret = args.remove("ret");
        let out_args = rec.get("out").and_then(Value::as_object).cloned().unwrap_or_default();
        if depth > 0 {
            let rng = rec.pointer("/post/rng").and_then(|r| serde_json::from_value(r.clone()).ok());
            let (light, threw) = (rec.get("light").is_some(), rec.get("threw").is_some());
            let call = Call { f: f.clone(), ent, args: args.clone(), ret: ret.clone(), rng, out: out_args.clone(), light, threw, out_lost: false };
            pending[depth].push(Pending { call, skip, seq });
        }
        if skip || rec.get("threw").is_some() {
            continue;
        }
        let (Some(pre), Some(post)) = (rec.get("pre"), rec.get("post")) else { continue };
        let (Ok(mut pre), Ok(mut post)) = (serde_json::from_value::<Snap>(pre.clone()), serde_json::from_value::<Snap>(post.clone())) else {
            continue;
        };
        drop_foreign(&mut pre);
        drop_foreign(&mut post);
        let seq = seq.unwrap_or(0);
        let partial = kids.iter().any(|k| k.skip);
        let enc = rec.get("enc").and_then(Value::as_u64).unwrap_or(0) as u8;
        let map = rec.get("map").and_then(|m| serde_json::from_value(m.clone()).ok()).or_else(|| opt.map.clone());
        let post = diff(&pre, post);
        let msg = rec.get("msg").and_then(Value::as_str).map(str::to_owned);
        let calls = kids.into_iter().map(|k| k.call).collect();
        let v = Vector { f: f.clone(), ent, args, ret, out: out_args, msg, pre, around: Vec::new(), post, calls, partial, oracle: false, enc, map, unrecorded: Vec::new(), tier: None, judged: None, src: format!("{run}#{seq}"), dir: Default::default(), null_ret: false, lost: Vec::new() };
        // An overload forwarding to its namesake (same fn name, `this` and args): the inner record
        // is the vector; the outer can't tell the port which overload it is.
        // A light inner record makes no vector, so the outer stays.
        if let [only] = v.calls.as_slice()
            && !only.light
            && only.f == v.f
            && only.ent == v.ent
            && only.args == v.args
        {
            continue;
        }
        let e = sum.per_fn.entry(f.clone()).or_default();
        e.0 += 1;
        let list = kept.entry(f.clone()).or_default();
        let n = shapes.entry((f, shape(&v))).or_default();
        if list.len() < opt.cap && *n < opt.per_shape {
            *n += 1;
            e.1 += 1;
            let mut v = v;
            let t = rec.get("t").and_then(Value::as_f64);
            if let (Some(c), Some(t)) = (&clients, t) {
                c.fill(&mut v, t)?;
            }
            if let (Some(a), Some(t)) = (&around, t) {
                a.fill(&mut v, t)?;
            }
            list.push(v);
        }
    }
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;
    for (f, list) in &kept {
        let path = out.join(format!("{f}.jsonl"));
        let mut w = std::io::BufWriter::new(std::fs::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?);
        for v in list {
            let line = serde_json::to_string(v).map_err(|e| e.to_string())?;
            writeln!(w, "{line}").map_err(|e| e.to_string())?;
            sum.vectors += 1;
        }
    }
    Ok(sum)
}

/// Drops the paths whose first member the node's type lacks: the tap marks those on the first node to show a
/// mistake in the arm list, and a bench would count them as fields it can't set.
fn drop_foreign(s: &mut Snap) {
    for n in &mut s.nodes {
        n.v.retain(|k, v| {
            let first = k.split('.').next().unwrap_or(k);
            v.get("$unrecorded").is_none() || v.get("why").and_then(Value::as_str).and_then(|w| w.strip_prefix("no member ")) != Some(first)
        });
    }
}

/// `post` minus what equals `pre`. Exit re-walks entry's nodes first, in order, so a killed node from
/// an older tap (`"id": null`) takes the id of the pre node at its position.
fn diff(pre: &Snap, post: Snap) -> Snap {
    let nodes = post
        .nodes
        .into_iter()
        .enumerate()
        .filter_map(|(i, mut n)| {
            if let Some(p) = pre.nodes.get(i).filter(|p| p.ty == n.ty && n.id.is_none()) {
                n.id = p.id;
                n.host = n.host.or(p.host);
            }
            let old = match n.part() {
                Some((host, at)) => pre.part(host, at),
                None => n.id.and_then(|id| pre.node(id)),
            };
            let Some(old) = old else { return Some(n) };
            let v: Map<String, Value> = n.v.into_iter().filter(|(k, val)| old.v.get(k) != Some(val)).collect();
            let inv = if n.inv != old.inv { n.inv } else { None };
            let save = if n.save != old.save { n.save } else { None };
            let keep = !v.is_empty() || inv.is_some() || save.is_some() || n.destroyed;
            let save_rt = n.save_rt.filter(|_| save.is_some());
            keep.then_some(Node { v, inv, save, save_rt, ..n })
        })
        .collect();
    let s = post.s.into_iter().filter(|(k, val)| pre.s.get(k) != Some(val)).collect();
    let rng = if post.rng != pre.rng { post.rng } else { None };
    Snap { nodes, s, clk: None, rrt: None, rng, dt: None, fxt: None, tdbl: None, names: None }
}

/// The outcome's shape: `this` type, what changed (positions, not values), return value, callees.
fn shape(v: &Vector) -> String {
    let ty = v.this().map(|n| n.ty.as_str()).unwrap_or("");
    let mut s = format!("{ty}|ret={}|", v.ret.as_ref().map(Value::to_string).unwrap_or_default());
    for n in &v.post.nodes {
        let rel = if n.id == v.ent { "this".to_string() } else { n.ty.clone() };
        let mut keys: Vec<&String> = n.v.keys().collect();
        keys.sort();
        let save = if n.destroyed { "+killed" } else if n.save.is_some() { "+save" } else { "" };
        s.push_str(&format!("{rel}:{keys:?}{}{save};", if n.inv.is_some() { "+inv" } else { "" }));
    }
    let mut statics: Vec<&String> = v.post.s.keys().collect();
    statics.sort();
    s.push_str(&format!("s:{statics:?}|rng:{}|", v.post.rng.is_some()));
    // a Save's disk and network forms are separate outcomes, as is whether it wrote the msg
    if let Some(info) = v.save_info() {
        let wrote = v.msg.as_deref() != info.get("msg").and_then(Value::as_str);
        s.push_str(&format!("disk:{}|wrote:{wrote}|", info.get("forDisk").and_then(Value::as_bool).unwrap_or(true)));
    }
    for c in &v.calls {
        s.push_str(&c.f);
        s.push(',');
    }
    s
}
