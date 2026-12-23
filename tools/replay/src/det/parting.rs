//! Where two send streams (`sends.rs`) first part. Exact means same bytes, same frame, same order: a
//! same-frame swap is a divergence, except across streams inside a connection's join span (`join_span.rs`)
//! or one threaded-snapshot flush (`threaded.rs`).

use std::collections::HashMap;

use super::join_span::{self, Fault, Kind};
use super::sends::Msg;
use super::threaded::{self, Broken};
use crate::spawndiff::first::First;

/// The sends stream's first divergence, and what the order rules excused before it.
pub struct Judged {
    pub first: Option<First>,
    /// Sends the join-span rule excused.
    pub excused: usize,
    /// The flushes the threaded-snapshot rule excused.
    pub threaded: Vec<Flush>,
}

pub struct Flush {
    pub conn: usize,
    pub frame: i64,
    pub sends: usize,
}

impl Judged {
    pub fn threaded_sends(&self) -> usize {
        self.threaded.iter().map(|t| t.sends).sum()
    }

    /// report.txt's lines for what was excused.
    pub fn excused_text(&self) -> String {
        let mut s = String::new();
        if self.excused > 0 {
            s += &format!("  join span: {} sends out of vanilla's order excused (every stream in order)\n", self.excused);
        }
        if !self.threaded.is_empty() {
            let at: Vec<String> = self.threaded.iter().map(|t| format!("conn {} f{} {}", t.conn, t.frame, t.sends)).collect();
            s += &format!("  threaded snapshots: {} sends out of vanilla's order excused: {}\n", self.threaded_sends(), at.join(", "));
        }
        s
    }
}

/// One connection's first parting: (frame, what, index for the context).
type Part = (i64, String, usize);

/// The connections' earliest parting. `relax`: whether the threaded-snapshot rule applies.
pub fn diverge(van: &[Vec<Msg>], ours: &[Vec<Msg>], names: &HashMap<u8, String>, relax: bool) -> Judged {
    let name = |m: &Msg| format!("{}({}B #{})", names.get(&m.ty).map_or_else(|| m.ty.to_string(), Clone::clone), m.len, &m.h[..6]);
    let unordered = relax.then(|| threaded::per_frame(van));
    let mut j = Judged { first: None, excused: 0, threaded: Vec::new() };
    for c in 0..van.len().max(ours.len()) {
        let (a, b) = (van.get(c).map_or(&[][..], Vec::as_slice), ours.get(c).map_or(&[][..], Vec::as_slice));
        let Some((frame, what, i)) = conn(c, a, b, unordered.as_ref(), &name, &mut j) else { continue };
        let ctx = |s: &[Msg], who: &str| s.iter().skip(i).take(4).map(|m| format!("{who} f{} {}", m.f, name(m))).collect::<Vec<_>>();
        if j.first.as_ref().is_none_or(|f| frame < f.frame) {
            j.first = Some(First { stream: "sends", frame, what, context: [ctx(a, "vanilla"), ctx(b, "ours")].concat() });
        }
    }
    j
}

/// Exact, except that a parting inside both sides' join span or inside a threaded flush is judged by that
/// rule; when it passes, exactly again after it. Adds what it excused to `j`.
fn conn(c: usize, a: &[Msg], b: &[Msg], unordered: Option<&HashMap<i64, usize>>, name: &dyn Fn(&Msg) -> String, j: &mut Judged) -> Option<Part> {
    let join = join_span::span(a, |m| m.rpc).zip(join_span::span(b, |m| m.rpc)).filter(|(sa, sb)| sa.0 == sb.0);
    let mut from = 0;
    loop {
        let i = (from..a.len().max(b.len())).find(|&i| a.get(i) != b.get(i))?;
        if let Some((sa, sb)) = join.filter(|(sa, sb)| i >= sa.0 && i < sa.1.max(sb.1)) {
            match join_span::judge(&a[sa.0..sa.1], &b[sb.0..sb.1], |m| m.ent) {
                Ok(n) => j.excused += n,
                Err(f) => return Some(fault(&format!("conn {c} join span"), &a[sa.0..sa.1], &b[sb.0..sb.1], sa.0, &f, name)),
            }
            from = sa.1;
            continue;
        }
        let Some((counts, (lo, hi))) = unordered.zip(threaded::span(a, i)) else { return Some(exact(c, a, b, i, name)) };
        let (frame, x, y) = (a[i].f, &a[lo..hi], &b[lo..hi.min(b.len())]);
        let label = format!("conn {c} threaded snapshots of frame {frame}");
        let what = match threaded::judge(x, y, counts.get(&frame).copied().unwrap_or(0)) {
            Ok(sends) => {
                j.threaded.push(Flush { conn: c, frame, sends });
                from = hi;
                continue;
            }
            Err(Broken::Stream(f)) => fault(&label, x, y, lo, &f, name).1,
            Err(Broken::Batches { reversed, batches }) => format!("{label}: {reversed} threaded sends in reversed order, {batches} batches"),
        };
        // the exact parting's frame: a fault in ours' later sends must not move the prefix past it
        return Some((exact(c, a, b, i, name).0, what, i));
    }
}

fn exact(c: usize, a: &[Msg], b: &[Msg], i: usize, name: &dyn Fn(&Msg) -> String) -> Part {
    let what = match (a.get(i), b.get(i)) {
        (Some(x), Some(y)) if x.f == y.f && b[i..].iter().take_while(|m| m.f == x.f).any(|m| m.h == x.h) => {
            format!("conn {c} send #{i}: out of order in frame {}: vanilla sends {} first, ours {}", x.f, name(x), name(y))
        }
        (Some(x), Some(y)) if x.h == y.h => format!("conn {c} send #{i}: {} at vanilla frame {}, ours {}", name(x), x.f, y.f),
        (Some(x), Some(y)) => format!("conn {c} send #{i}: vanilla {} at {}, ours {} at {}", name(x), x.f, name(y), y.f),
        (Some(x), None) => format!("conn {c} send #{i}: vanilla {} at {}, ours sends no more", name(x), x.f),
        (None, Some(y)) => format!("conn {c} send #{i}: ours {} at {}, vanilla sends no more", name(y), y.f),
        (None, None) => unreachable!("a parting index has a send on one side"),
    };
    let frame = [a.get(i), b.get(i)].into_iter().flatten().map(|m| m.f).min().unwrap_or(0);
    (frame, what, i)
}

fn fault(label: &str, a: &[Msg], b: &[Msg], from: usize, f: &Fault, name: &dyn Fn(&Msg) -> String) -> Part {
    let (x, y) = (f.van.map(|i| &a[i]), f.ours.map(|i| &b[i]));
    let side = |m: Option<&Msg>| m.map_or_else(|| "none".to_owned(), |m| format!("{} at {}", name(m), m.f));
    let kind = match f.kind {
        Kind::Missing => "missing in ours",
        Kind::Extra => "extra in ours",
        Kind::OutOfOrder => "out of order",
    };
    let stream = f.stream.map_or_else(|| "main".to_owned(), |e| format!("entity {e}"));
    let what = format!("{label}, stream {stream}: {kind}: vanilla {}, ours {}", side(x), side(y));
    let frame = [x, y].into_iter().flatten().map(|m| m.f).min().unwrap_or(0);
    (frame, what, from + f.van.or(f.ours).unwrap_or(0))
}

#[cfg(test)]
#[path = "parting_tests.rs"]
mod tests;
