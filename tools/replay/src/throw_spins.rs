//! The start spin of each recorded `DoThrow` (rsf_server `weapons::tumble`), tagged with its throw. RandTap has no
//! record of the three draws, but they are the last ones before the fuse draw of the same call, so the generator's
//! state at that fuse draw, stepped back three times, is the state they began at.

use rsf_net::tap::Record;
use rsf_net::{Direction, Packet};
use rsf_server::rand::UnityRandom;
use rsf_server::weapons::thrown::DO_THROW;
use rsf_server::weapons::tumble::{DO_THROW_IMPL, throw_tag};

use capdiff::names::Names;

use crate::draws::Rec;

const FUSES: [&str; 2] = ["TimedExplosive.GetRandomTimerTime", "DudTimedExplosive.GetRandomTimerTime"];
/// A throw's fuse is drawn while its packet is handled: before the next packet's, and never later than this.
const HANDLED_WITHIN: f64 = 0.01;
/// How long the throw result may take to reach the tap's write thread.
const SENT_WITHIN: f64 = 0.1;
/// Every tumbling weapon's `tumbleVelocity` (build 26139947); a result that is no such spin leaves its throw unpinned.
const TUMBLE: f32 = 40.0;

struct Throw {
    t: f64,
    /// The next inbound packet of any connection.
    until: f64,
    tag: u64,
    /// The angular velocity vanilla told a predicting client; `Some(None)`: it predicted and heard nothing.
    told: Option<Option<[f32; 3]>>,
}

fn floats(b: &[u8]) -> Option<[f32; 3]> {
    let part = |i: usize| Some(f32::from_le_bytes(b.get(i * 4..i * 4 + 4)?.try_into().ok()?));
    Some([part(0)?, part(1)?, part(2)?])
}

fn throws(recs: &[Record], names: &Names) -> Vec<Throw> {
    let rpc = |r: &Record, d: Direction| match Packet::decode(d, &r.raw) {
        Ok(Packet::RpcMessage(m)) => Some(m),
        _ => None,
    };
    // (time, connection, throw id, angular velocity) per result
    let results: Vec<(f64, u64, [u8; 4], [f32; 3])> = recs
        .iter()
        .filter(|r| r.dir == "out" && r.ty.eq_ignore_ascii_case("RPCMessage"))
        .filter_map(|r| {
            let m = rpc(r, Direction::ServerToClient).filter(|m| names.get(m.name_id).eq_ignore_ascii_case("Client_ThrowResult"))?;
            Some((r.t, r.conn, m.args.get(..4)?.try_into().ok()?, floats(m.args.get(m.args.len().checked_sub(12)?..)?)?))
        })
        .collect();
    let mut inbound: Vec<&Record> = recs.iter().filter(|r| r.dir == "in").collect();
    inbound.sort_by(|a, b| a.t.total_cmp(&b.t));
    let mut out = Vec::new();
    for (i, r) in inbound.iter().enumerate() {
        let Some(m) = rpc(r, Direction::ClientToServer).filter(|m| m.name_id == DO_THROW) else { continue };
        let Some(id) = m.args.last_chunk::<4>() else { continue };
        let result = results.iter().find(|x| x.1 == r.conn && x.2 == *id && (r.t..r.t + SENT_WITHIN).contains(&x.0));
        out.push(Throw {
            t: r.t,
            until: inbound.get(i + 1).map_or(f64::INFINITY, |n| n.t).min(r.t + HANDLED_WITHIN),
            tag: throw_tag(&m.args),
            told: (*id != [0; 4]).then(|| result.map(|x| x.3)),
        });
    }
    out
}

/// Unity's generator one step back.
fn back([x, y, z, w]: [u32; 4]) -> [u32; 4] {
    let v = w ^ z ^ (z >> 19);
    let t = v ^ (v >> 8) ^ (v >> 16) ^ (v >> 24);
    [t ^ (t << 11) ^ (t << 22), x, y, z]
}

/// Whether the generator went from `from` to `to` in fewer draws than a spin takes.
fn too_close(from: [u32; 4], to: [u32; 4]) -> bool {
    let mut g = UnityRandom::from_state(from);
    (0..3).any(|_| {
        let here = g.s == to;
        g.next_u32();
        here
    })
}

fn spin(s0: [u32; 4]) -> [f32; 3] {
    let mut g = UnityRandom::from_state(s0);
    std::array::from_fn(|_| g.range(-1.0, 1.0) * TUMBLE)
}

/// The spin's record for the fuse draw at `i`, unless something says that throw had none.
fn before_fuse(rand: &[Rec], i: usize, told: Option<Option<[f32; 3]>>) -> Option<Rec> {
    let fuse = &rand[i];
    if i > 0 && too_close(rand[i - 1].s1, fuse.s0) {
        return None;
    }
    let s0 = back(back(back(fuse.s0)));
    if told.is_some_and(|w| w != Some(spin(s0))) {
        return None;
    }
    // a dud's inner call is written first: the spin sits beside the outer one
    let depth = rand[i..].iter().take_while(|r| r.s0 == fuse.s0).map(|r| r.depth).min()?;
    Some(Rec { site: DO_THROW_IMPL.into(), depth, s0, s1: fuse.s0, ent: None, tag: 0, ..fuse.clone() })
}

/// The index of the recorded `DoThrowImpl` call around the draw at `i`: the next record of a lesser depth.
fn enclosing(rand: &[Rec], i: usize) -> Option<usize> {
    let j = i + rand[i..].iter().position(|r| r.depth < rand[i].depth && r.site == DO_THROW_IMPL)?;
    (rand[j].t - rand[i].t < HANDLED_WITHIN).then_some(j)
}

fn assign(rand: &mut Vec<Rec>, throws: &[Throw]) {
    let recorded = rand.iter().any(|r| r.site == DO_THROW_IMPL);
    let mut new = Vec::new();
    for th in throws {
        let fuse = rand.iter().position(|r| FUSES.contains(&r.site.as_str()) && r.t >= th.t && r.t <= th.until);
        let Some(i) = fuse else { continue };
        if recorded {
            if let Some(j) = enclosing(rand, i) {
                rand[j].tag = th.tag;
            }
        } else if let Some(r) = before_fuse(rand, i, th.told) {
            new.push((i, Rec { tag: th.tag, ..r }));
        }
    }
    for (i, r) in new.into_iter().rev() {
        rand.insert(i, r);
    }
    // a call no throw claims would go to whichever throw draws next
    rand.retain(|r| r.site != DO_THROW_IMPL || r.tag != 0);
}

/// Adds each throw's spin to `rand` (with the tap's own times: before any warp).
pub fn add(rand: &mut Vec<Rec>, recs: &[Record], names: &Names) {
    if rand.iter().any(|r| FUSES.contains(&r.site.as_str())) {
        assign(rand, &throws(recs, names));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: [u32; 4] = [123_456_789, 362_436_069, 521_288_629, 88_675_123];

    fn after(n: usize) -> [u32; 4] {
        let mut g = UnityRandom::from_state(START);
        (0..n).for_each(|_| {
            g.next_u32();
        });
        g.s
    }

    fn rec(t: f64, site: &str, depth: u32, s0: [u32; 4], s1: [u32; 4]) -> Rec {
        Rec { t, site: site.into(), depth, s0, s1, ent: None, tag: 0 }
    }

    fn throw(t: f64, tag: u64, told: Option<Option<[f32; 3]>>) -> Throw {
        Throw { t, until: t + 0.001, tag, told }
    }

    fn spins(rand: &[Rec]) -> Vec<(usize, u64, [u32; 4])> {
        rand.iter().enumerate().filter(|(_, r)| r.site == DO_THROW_IMPL).map(|(i, r)| (i, r.tag, r.s0)).collect()
    }

    #[test]
    fn a_step_back_undoes_a_draw() {
        assert_eq!(back(after(1)), START);
        assert_eq!(back(back(back(after(9)))), after(6));
    }

    #[test]
    fn a_throws_spin_ends_where_its_own_fuse_draw_begins() {
        let mut rand = vec![
            rec(1.0, "Other", 0, START, after(1)),
            rec(2.0, FUSES[0], 1, after(4), after(5)),
            rec(2.0, FUSES[1], 0, after(4), after(6)),
            rec(3.0, FUSES[0], 0, after(9), after(10)),
        ];
        // the second throw was refused: the rocket fuse at 3.0 isn't its own
        assign(&mut rand, &[throw(1.9995, 7, None), throw(2.5, 8, None)]);
        assert_eq!(spins(&rand), [(1, 7, after(1))]);
        assert_eq!((rand[1].s1, rand[1].depth), (after(4), 0));
    }

    #[test]
    fn a_throw_without_three_draws_before_its_fuse_had_no_spin() {
        for n in 0..3 {
            let mut rand = vec![rec(1.0, "Other", 0, START, after(1)), rec(2.0, FUSES[0], 0, after(1 + n), after(2 + n))];
            assign(&mut rand, &[throw(1.9995, 7, None)]);
            assert_eq!(spins(&rand), [], "{n} draws");
        }
    }

    #[test]
    fn a_predicted_throw_must_have_been_told_that_spin() {
        let told = |w| {
            let mut rand = vec![rec(1.0, "Other", 0, START, after(1)), rec(2.0, FUSES[0], 0, after(5), after(6))];
            assign(&mut rand, &[throw(1.9995, 7, Some(w))]);
            spins(&rand).len()
        };
        assert_eq!(told(Some(spin(after(2)))), 1);
        assert_eq!((told(Some([0.0; 3])), told(None)), (0, 0), "a satchel's, and none heard");
    }

    #[test]
    fn a_recorded_call_is_tagged_and_an_unclaimed_one_dropped() {
        let mut rand = vec![
            rec(1.0, FUSES[0], 1, after(3), after(4)),
            rec(1.0, DO_THROW_IMPL, 0, START, after(4)),
            rec(5.0, DO_THROW_IMPL, 0, after(4), after(7)),
        ];
        assign(&mut rand, &[throw(0.9995, 7, None)]);
        assert_eq!(spins(&rand), [(1, 7, START)]);
    }
}
