//! Pass 1, streamed: what pairing needs from a whole side before the first frame — vanilla's frame
//! keys (ours' steps fold onto them), each side's span and fns, the fields a side always records
//! null ([`super::align::Blind`]) and `--user`'s entities.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use super::align::Blind;
use super::load::fold_key;
use super::records::{self, Rec, Which};

#[derive(Default)]
pub struct Scan {
    /// Vanilla's frame keys (`Time.time`), sorted: [`super::load::starts`], else a frame's latest `tt`.
    pub vkeys: Vec<f32>,
    /// First and last frame key with records; ours' folded onto `vkeys`.
    pub vspan: Option<(f32, f32)>,
    pub ospan: Option<(f32, f32)>,
    pub vfns: HashSet<String>,
    pub ofns: HashSet<String>,
    pub blind: Blind,
    /// Entities `--user`'s records name on each side (`ent` of a call whose `user` is it).
    pub v_user_ents: HashSet<u64>,
    pub o_user_ents: HashSet<u64>,
    pub v_unstamped: usize,
    pub o_unstamped: usize,
    pub v_capped: usize,
}

#[derive(Default)]
struct One {
    fns: HashSet<String>,
    user_ents: HashSet<u64>,
    /// fn → field → every value null so far.
    nulls: HashMap<String, HashMap<String, bool>>,
    /// frame → its latest `tt`.
    frames: BTreeMap<u64, u32>,
    unstamped: usize,
    capped: usize,
}

/// `armed`: only these fns' calls name `--user`'s entities.
fn side(path: &Path, which: Which, user: Option<u64>, armed: Option<&HashSet<String>>) -> Result<One, String> {
    let mut s = One::default();
    for r in records::open(path, which)? {
        let (frame, tt, c) = match r? {
            Rec::Call { frame, tt, call } => (frame, tt, call),
            Rec::Capped => {
                s.capped += 1;
                continue;
            }
            Rec::Unstamped => {
                s.unstamped += 1;
                continue;
            }
        };
        let e = s.frames.entry(frame).or_insert(tt);
        if f32::from_bits(tt) > f32::from_bits(*e) {
            *e = tt;
        }
        if user.is_some() && c.user == user && armed.is_none_or(|a| a.contains(&c.f))
            && let Some(e) = c.ent
        {
            s.user_ents.insert(e);
        }
        if !s.nulls.contains_key(&c.f) {
            s.nulls.insert(c.f.clone(), HashMap::new());
        }
        if let Some(per) = s.nulls.get_mut(&c.f) {
            for (k, x) in &c.v {
                match per.get_mut(k) {
                    Some(n) => *n &= x.is_null(),
                    None => _ = per.insert(k.clone(), x.is_null()),
                }
            }
        }
        if !s.fns.contains(&c.f) {
            s.fns.insert(c.f);
        }
    }
    Ok(s)
}

fn span(keys: impl Iterator<Item = f32>) -> Option<(f32, f32)> {
    keys.fold(None, |a, k| Some(a.map_or((k, k), |(lo, hi): (f32, f32)| (lo.min(k), hi.max(k)))))
}

pub fn scan(vp: &Path, op: &Path, starts: &BTreeMap<u64, f32>, user: Option<u64>, armed: Option<&HashSet<String>>) -> Result<Scan, String> {
    let v = side(vp, Which::Vanilla, user, armed)?;
    let vkey = |(f, tt): (&u64, &u32)| starts.get(f).copied().unwrap_or(f32::from_bits(*tt));
    let mut vkeys: Vec<f32> = v.frames.iter().map(vkey).chain(starts.values().copied()).collect();
    vkeys.sort_by(f32::total_cmp);
    vkeys.dedup();
    let o = side(op, Which::Ours, user, None)?;
    let blind = [&v.nulls, &o.nulls].into_iter().flatten().flat_map(|(f, per)| per.iter().filter(|e| *e.1).map(|(k, _)| (f.clone(), k.clone()))).collect();
    Ok(Scan {
        vspan: span(v.frames.iter().map(vkey)),
        ospan: span(o.frames.values().filter_map(|tt| fold_key(&vkeys, f32::from_bits(*tt)))),
        vkeys,
        vfns: v.fns,
        ofns: o.fns,
        blind,
        v_user_ents: v.user_ents,
        o_user_ents: o.user_ents,
        v_unstamped: v.unstamped,
        o_unstamped: o.unstamped,
        v_capped: v.capped,
    })
}
