//! Streams paired frames and applies moves: a missing call with an extra twin within `--shift`
//! seconds is `moved` (ours handles packets on its own step grid), taken out of both lists and
//! reported apart. Only frames within `--shift` of the one being matched are held.

use std::collections::VecDeque;

use super::align::{Blind, Ids, Paired, key, pair};
use super::load::{Call, Frame};

/// The first move: vanilla's frame time and call, ours' twin's.
pub type FirstMoved = (f32, Call, f32, Call);

pub struct Window<'a> {
    buf: VecDeque<Paired>,
    /// `buf[..next]` have had their missing calls matched.
    next: usize,
    ids: Ids<'a>,
    blind: &'a Blind,
    shift: f32,
    pub moved: usize,
    pub first_moved: Option<FirstMoved>,
}

impl<'a> Window<'a> {
    pub fn new(ids: Ids<'a>, blind: &'a Blind, shift: f32) -> Self {
        Self { buf: VecDeque::new(), next: 0, ids, blind, shift, moved: 0, first_moved: None }
    }

    /// Pairs a frame (keys ascending); returns the frames no later move can touch, in order.
    pub fn push(&mut self, tt: u32, v: Frame, o: Frame) -> Vec<Paired> {
        self.buf.push_back(pair(tt, v, o, self.ids, self.blind));
        let last = f32::from_bits(tt);
        while self.next < self.buf.len() && last > self.buf[self.next].t() + self.shift {
            self.moves(self.next);
            self.next += 1;
        }
        self.drain(false)
    }

    /// The rest, at the end of the stream.
    pub fn finish(&mut self) -> Vec<Paired> {
        while self.next < self.buf.len() {
            self.moves(self.next);
            self.next += 1;
        }
        self.drain(true)
    }

    /// Matched frames no unmatched one is within `--shift` of.
    fn drain(&mut self, all: bool) -> Vec<Paired> {
        let mut out = Vec::new();
        while self.next > 0 && (all || self.buf.get(self.next).is_some_and(|p| self.buf[0].t() < p.t() - self.shift)) {
            let Some(p) = self.buf.pop_front() else { break };
            out.push(p);
            self.next -= 1;
        }
        out
    }

    /// `buf[vf]`'s missing calls against the nearest frames' extras (the earlier on a tie).
    fn moves(&mut self, vf: usize) {
        let at = self.buf[vf].t();
        let mut near: Vec<usize> = (0..self.buf.len()).filter(|&of| of != vf && (at - self.shift..=at + self.shift).contains(&self.buf[of].t())).collect();
        near.sort_by(|&a, &b| (self.buf[a].t() - at).abs().total_cmp(&(self.buf[b].t() - at).abs()));
        let mut k = 0;
        while k < self.buf[vf].missing.len() {
            let v = self.buf[vf].missing[k];
            let want = key(&self.buf[vf].v.calls[v], Some(self.ids));
            let twin = near.iter().find_map(|&of| {
                let p = self.buf[of].extra.iter().position(|&o| {
                    let (f, e) = key(&self.buf[of].o.calls[o], None);
                    f == want.0 && (e.is_none() || e == want.1)
                })?;
                Some((of, p))
            });
            let Some((of, p)) = twin else {
                k += 1;
                continue;
            };
            let o = self.buf[of].extra.remove(p);
            self.buf[vf].missing.remove(k);
            self.moved += 1;
            if self.first_moved.is_none() {
                self.first_moved = Some((at, self.buf[vf].v.calls[v].clone(), self.buf[of].t(), self.buf[of].o.calls[o].clone()));
            }
        }
    }
}
