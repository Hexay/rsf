//! Passes 2 and 3's input: both sides' frames joined on vanilla's frame key, in key order, one at
//! a time. Each side's file is in frame order (records are written at call exit, on the main
//! thread), so a frame is complete once the next one's first record is read.

use std::collections::HashSet;
use std::iter::Peekable;
use std::path::{Path, PathBuf};

use super::keying::Keying;
use super::load::{Call, Frame, merge_partials, nest};
use super::records::{self, Rec, Records, Which};

/// Frames by vanilla key, in key order: (key bits, vanilla's frame, ours' steps folded onto it).
pub trait Source {
    fn next_frame(&mut self) -> Result<Option<(u32, Frame, Frame)>, String>;
}

/// What every frame goes through before pairing.
pub struct Prep<'a> {
    /// Vanilla: only these fns are kept from the first (ours' armed set), so large captures cost no memory.
    pub armed: Option<&'a HashSet<String>>,
    /// The fns compared (both sides keep only these, after nesting).
    pub fns: &'a HashSet<String>,
    /// (callee, host) [`super::fns_json::inlines`].
    pub inlines: &'a HashSet<(String, String)>,
    /// `--user`: the SteamID and each side's entities for it.
    pub user: Option<(u64, &'a HashSet<u64>, &'a HashSet<u64>)>,
}

type Raw = (u32, u64, Vec<Call>);

struct SideFrames<'a> {
    path: PathBuf,
    recs: Peekable<Records>,
    which: Which,
    keys: &'a dyn Keying,
    /// Vanilla's keys, sorted ([`Keying::ours`]).
    vkeys: &'a [f32],
    armed: Option<&'a HashSet<String>>,
    last: f32,
}

impl SideFrames<'_> {
    /// The next side frame: (key bits, its frame number, calls).
    fn next(&mut self) -> Result<Option<Raw>, String> {
        loop {
            let mut cur: Option<(u64, u32, Vec<Call>)> = None;
            while let Some(r) = self.recs.peek() {
                let (frame, tt) = match r {
                    Ok(Rec::Call { frame, tt, .. }) => (*frame, *tt),
                    Ok(_) => {
                        self.recs.next();
                        continue;
                    }
                    Err(e) => return Err(e.clone()),
                };
                if cur.as_ref().is_some_and(|c| c.0 != frame) {
                    break;
                }
                let Some(Ok(Rec::Call { call, .. })) = self.recs.next() else { break };
                let c = cur.get_or_insert((frame, tt, Vec::new()));
                if f32::from_bits(tt) > f32::from_bits(c.1) {
                    c.1 = tt;
                }
                if self.armed.is_none_or(|a| a.contains(&call.f)) {
                    c.2.push(call);
                }
            }
            let Some((frame, tt, calls)) = cur else { return Ok(None) };
            let key = match self.which {
                Which::Vanilla => self.keys.vanilla(frame, tt),
                Which::Ours => self.keys.ours(self.vkeys, frame, tt),
            };
            let Some(key) = key else { continue };
            if key < self.last {
                return Err(format!("{}: frame {frame} (t {key}) after t {}: records out of frame order", self.path.display(), self.last));
            }
            self.last = key;
            return Ok(Some((key.to_bits(), frame, calls)));
        }
    }
}

pub struct Joined<'a> {
    v: SideFrames<'a>,
    o: SideFrames<'a>,
    vnext: Option<Raw>,
    onext: Option<Raw>,
    prep: &'a Prep<'a>,
}

pub fn join<'a>(vp: &Path, op: &Path, keys: &'a dyn Keying, vkeys: &'a [f32], prep: &'a Prep<'a>) -> Result<Joined<'a>, String> {
    let side = |p: &Path, which, armed| -> Result<SideFrames<'a>, String> {
        Ok(SideFrames { path: p.to_path_buf(), recs: records::open(p, which)?.peekable(), which, keys, vkeys, armed, last: f32::NEG_INFINITY })
    };
    let mut v = side(vp, Which::Vanilla, prep.armed)?;
    let mut o = side(op, Which::Ours, None)?;
    let (vnext, onext) = (v.next()?, o.next()?);
    Ok(Joined { v, o, vnext, onext, prep })
}

/// Calls one key may gather: a frozen clock (a det capture's boot under time keys) would put a
/// whole boot under one key, in memory at once.
const MAX_FRAME_CALLS: usize = 2_000_000;

fn gather(s: &mut SideFrames, next: &mut Option<Raw>, key: u32) -> Result<Frame, String> {
    let mut fr = Frame::default();
    while next.as_ref().is_some_and(|n| n.0 == key) {
        let Some((_, f, calls)) = next.take() else { break };
        fr.f.push(f);
        fr.calls.extend(calls);
        if fr.calls.len() > MAX_FRAME_CALLS {
            return Err(format!(
                "{}: over {MAX_FRAME_CALLS} calls share frame key {} (frames {}..{f}): a frozen clock? det captures pair by frame index (det mode)",
                s.path.display(),
                f32::from_bits(key),
                fr.f[0]
            ));
        }
        *next = s.next()?;
    }
    Ok(fr)
}

impl Source for Joined<'_> {
    fn next_frame(&mut self) -> Result<Option<(u32, Frame, Frame)>, String> {
        let t = |n: &Option<Raw>| n.as_ref().map(|x| f32::from_bits(x.0));
        let key = match (t(&self.vnext), t(&self.onext)) {
            (None, None) => return Ok(None),
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) | (None, Some(a)) => a,
        }
        .to_bits();
        let mut v = gather(&mut self.v, &mut self.vnext, key)?;
        let mut o = gather(&mut self.o, &mut self.onext, key)?;
        self.prep.vanilla(&mut v);
        self.prep.ours(&mut o);
        Ok(Some((key, v, o)))
    }
}

impl Prep<'_> {
    fn keep(&self, fr: &mut Frame) {
        let gone: Vec<bool> = fr.calls.iter().map(|c| !self.fns.contains(&c.f)).collect();
        super::load::remove(&mut fr.calls, &gone);
    }

    pub fn vanilla(&self, fr: &mut Frame) {
        nest(&mut fr.calls);
        // an overload calling its sibling (CanInteract(), CanInteract(bool)) is one call
        merge_partials(&mut fr.calls);
        super::fns_json::drop_inlined(fr, self.inlines);
        if let Some((u, ents, _)) = self.user {
            super::load::for_user(fr, u, ents);
        }
        self.keep(fr);
    }

    pub fn ours(&self, fr: &mut Frame) {
        nest(&mut fr.calls);
        merge_partials(&mut fr.calls);
        if let Some((u, _, ents)) = self.user {
            super::load::for_user(fr, u, ents);
        }
        self.keep(fr);
    }
}
