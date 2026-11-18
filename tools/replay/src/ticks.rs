//! When vanilla's `InventoryUpdate` invoke ran for the player (rsf_server::entity::inventory pins
//! `inventory_ticks`): its period is `0.1 × Random.Range(0.99, 1.01)` per wake and server hitches
//! shift it, so the server follows the recorded runs instead of its own grid.

use capdiff::names::Names;
use rsf_net::{Direction, Packet};

use crate::plan::{Life, Plan};

/// A reply this close after a client packet is that packet's (an RPC's immediate update), not a tick.
const IMMEDIATE: f64 = 0.004;
/// A fit needs this many runs over this many seconds, all within this much of the grid (a run
/// lands in the first frame past its due), and every other period spread twice as wide.
const FIT_RUNS: usize = 5;
const FIT_SPAN: f64 = 20.0;
const FIT_SPREAD: f64 = 0.025;
const FIT_STEPS: usize = 20_000;
/// The inlier fit (some observed runs are RPC replies a frame late, not ticks): this many runs
/// within this window of one phase, and every other period's best count at most this share.
const FIT_INLIERS: usize = 8;
const FIT_WINDOW: f64 = 0.008;
const FIT_RIVAL: f64 = 0.75;

fn periods() -> impl Iterator<Item = f64> {
    (0..=FIT_STEPS).map(|i| 0.099 + 0.002 * i as f64 / FIT_STEPS as f64)
}

/// The repeat (`0.1 × Random.Range(0.99, 1.01)`) whose grid one wake's runs fit, when one clearly
/// does: runs = due + frame lag, so `(run − first) mod repeat` gathers within a frame. Every run
/// on the grid (`strict_period`), else most of them (`inlier_period`).
pub fn inventory_period(ticks: &[f64]) -> Option<f64> {
    let (first, last) = (*ticks.first()?, *ticks.last()?);
    if ticks.len() < FIT_RUNS || last - first < FIT_SPAN {
        return None;
    }
    strict_period(ticks).or_else(|| inlier_period(ticks))
}

/// The most runs within `FIT_WINDOW` of one phase of `p`.
fn inliers(ticks: &[f64], p: f64) -> usize {
    let mut r: Vec<f64> = ticks.iter().map(|t| (t - ticks[0]).rem_euclid(p)).collect();
    r.sort_by(f64::total_cmp);
    let n = r.len();
    let at = |k: usize| if k < n { r[k] } else { r[k - n] + p };
    let (mut j, mut best) = (0, 0);
    for i in 0..n {
        j = j.max(i);
        while j < i + n && at(j) - at(i) <= FIT_WINDOW {
            j += 1;
        }
        best = best.max(j - i);
    }
    best
}

/// The period with the most inliers, when no period outside its basin comes close; the middle
/// of the tied periods in its basin.
fn inlier_period(ticks: &[f64]) -> Option<f64> {
    let counts: Vec<(usize, f64)> = periods().map(|p| (inliers(ticks, p), p)).collect();
    let &(best, p) = counts.iter().max_by_key(|c| c.0)?;
    let basin = 0.005 / (ticks[ticks.len() - 1] - ticks[0]);
    let rival = counts.iter().filter(|c| (c.1 - p).abs() > basin).map(|c| c.0).max().unwrap_or(0);
    if best < FIT_INLIERS || rival as f64 > FIT_RIVAL * best as f64 {
        return None;
    }
    let tied: Vec<f64> = counts.iter().filter(|c| c.0 == best && (c.1 - p).abs() <= basin).map(|c| c.1).collect();
    Some(tied.iter().sum::<f64>() / tied.len() as f64)
}

fn strict_period(ticks: &[f64]) -> Option<f64> {
    let (first, last) = (ticks[0], ticks[ticks.len() - 1]);
    let spread = |p: f64| {
        let mut r: Vec<f64> = ticks.iter().map(|t| (t - first).rem_euclid(p)).collect();
        r.sort_by(f64::total_cmp);
        let widest = r.windows(2).map(|w| w[1] - w[0]).fold(r[0] + p - r[r.len() - 1], f64::max);
        p - widest
    };
    let scored: Vec<(f64, f64)> = periods().map(|p| (spread(p), p)).collect();
    let (best, p) = scored.iter().copied().min_by(|a, b| a.0.total_cmp(&b.0))?;
    // Periods this close share the best one's basin (a phase drift under half a frame).
    let basin = 0.005 / (last - first);
    let rival = scored.iter().filter(|s| (s.1 - p).abs() > basin).map(|s| s.0).fold(f64::INFINITY, f64::min);
    (best <= FIT_SPREAD && rival >= 2.0 * best).then_some(p)
}

/// Seconds after the life's FinishLoading of each observed run: `note.craft_start` /
/// `note.craft_done` (ItemCrafter.ServerUpdate) and own `UpdatedItemContainer`s no client packet
/// caused.
pub fn inventory_ticks(plan: &Plan, life: &Life, names: &Names) -> Vec<f64> {
    let own = plan.session.own_id;
    let mut last_in = f64::NEG_INFINITY;
    let mut out: Vec<f64> = Vec::new();
    for p in plan.session.packets.iter().filter(|p| p.t < life.end) {
        if p.dir == Direction::ClientToServer {
            if !matches!(p.packet, Some(Packet::Tick(_))) {
                last_in = p.t;
            }
            continue;
        }
        if p.t < life.finish_loading {
            continue;
        }
        let tick = match &p.packet {
            Some(Packet::ConsoleCommandS2C(c)) => {
                c.0.starts_with("note.craft_start") || c.0.starts_with("note.craft_done")
            }
            Some(Packet::RpcMessage(r)) => {
                Some(r.entity) == own
                    && names.get(r.name_id) == "updateditemcontainer"
                    && p.t - last_in > IMMEDIATE
            }
            _ => false,
        };
        let at = p.t - life.finish_loading;
        if tick && out.last().is_none_or(|&l| at - l > IMMEDIATE) {
            out.push(at);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::inventory_period;

    #[test]
    fn fits_the_repeat_through_frame_lag() {
        let repeat = 0.100_712;
        let ks = [0u32, 37, 41, 160, 161, 402, 655];
        let runs: Vec<f64> = ks.iter().enumerate().map(|(i, &k)| 3.2 + f64::from(k) * repeat + 0.003 * (i % 4) as f64).collect();
        let p = inventory_period(&runs);
        assert!(p.is_some_and(|p| (p - repeat).abs() < 2e-6), "{p:?}");
        assert_eq!(inventory_period(&runs[..3]), None);
    }

    #[test]
    fn fits_the_repeat_past_late_replies() {
        let repeat = 0.099_37;
        let ks = [0u32, 20, 21, 22, 90, 91, 200, 260, 380, 381, 500, 610];
        let mut runs: Vec<f64> = ks.iter().enumerate().map(|(i, &k)| 1.5 + f64::from(k) * repeat + 0.002 * (i % 3) as f64).collect();
        runs.extend([5.0 * repeat + 0.041, 150.0 * repeat + 0.063, 300.0 * repeat + 0.027, 420.0 * repeat + 0.055].map(|t| t + 1.5));
        runs.sort_by(f64::total_cmp);
        let p = inventory_period(&runs);
        assert!(p.is_some_and(|p| (p - repeat).abs() < 2e-5), "{p:?}");
        let few: Vec<f64> = runs.iter().copied().filter(|t| *t < 20.0).collect();
        assert_eq!(inventory_period(&few), None, "under 20 s: no fit");
    }
}
