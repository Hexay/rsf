//! Owners of InvokeLog's id-0 component invokes (`BaseAIBrain.TickMovement`) whose `where` no
//! id'd invoke logged: a brain's row shows the pose its previous TickMovement set, which a moving
//! NPC's NetworkPositionTick may never log. The row joins the run list of the one same-prefab
//! owner whose schedule it continues: its due lies within `random` of the owner's previous run
//! rescheduled, and the owner's next run continues it in turn (but not the previous run directly).

use std::collections::HashMap;

use crate::entity::invoke_handler::reschedule;

/// (frame, due, repeat, random)
type Run = (i64, f32, f32, f32);

fn run(p: &[&str]) -> Option<Run> {
    Some((p[0].parse().ok()?, p[3].parse().ok()?, p[7].parse().ok()?, p[8].parse().ok()?))
}

fn prefab<'a>(p: &[&'a str]) -> &'a str {
    p.get(9).map_or("", |w| w.split('@').next().unwrap_or(""))
}

/// Whether `next_due` is `prev`'s reschedule plus a `Random.Range(-random, random)`.
fn continues(prev: Run, next_due: f32) -> bool {
    let base = reschedule(prev.0 as f32 * super::census::DT, prev.1, prev.2);
    (next_due - base).abs() <= prev.3 * 1.000_01 + 1e-6
}

/// Re-owns `orphans` (indices into `lines`, in log order) by due continuity; an orphan with no
/// single fitting owner keeps its place id.
pub(super) fn by_due(lines: &[Vec<&str>], ids: &mut [u64], orphans: &[usize]) {
    let Some(first) = lines.first().and_then(|p| p[0].parse::<i64>().ok()) else { return };
    let mut runs: HashMap<(&str, u64), (Vec<Run>, &str)> = HashMap::new();
    for (i, p) in lines.iter().enumerate() {
        let Some(r) = run(p).filter(|r| r.0 != first && r.3 > 0.0) else { continue };
        if orphans.binary_search(&i).is_err() && ids[i] >> 63 == 0 {
            runs.entry((p[4], ids[i])).or_insert_with(|| (Vec::new(), prefab(p))).0.push(r);
        }
    }
    for &o in orphans {
        let p = &lines[o];
        let Some(me) = run(p).filter(|r| r.0 != first) else { continue };
        let fits = |list: &Vec<Run>| {
            let at = list.partition_point(|r| r.0 < me.0);
            let Some(&a) = at.checked_sub(1).map(|i| &list[i]) else { return false };
            let b = list.get(at).copied();
            b.is_none_or(|b| b.0 != me.0 && continues(me, b.1) && !continues(a, b.1)) && continues(a, me.1)
        };
        let mut hit = runs.iter().filter(|((m, _), (list, pf))| *m == p[4] && *pf == prefab(p) && fits(list)).map(|(k, _)| *k);
        let (Some(k), None) = (hit.next(), hit.next()) else { continue };
        ids[o] = k.1;
        if let Some((list, _)) = runs.get_mut(&k) {
            let at = list.partition_point(|r| r.0 < me.0);
            list.insert(at, me);
        }
    }
}
