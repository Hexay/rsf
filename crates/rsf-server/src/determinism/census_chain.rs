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

#[cfg(test)]
mod tests {
    #[test]
    fn brain_row_at_an_unlogged_pose_takes_its_schedules_owner() {
        let log = "1 InvokeHandler 0 0 X.Y T 9 -1 0 a.prefab@0\n\
            10 InvokeHandler 3 0.3125 BaseEntity.NetworkPositionTick TunnelDweller 5 0.095 0.005 td.prefab@1\n\
            10 InvokeHandler 4 0.3125 BaseAIBrain.TickMovement ScientistBrain 0 0.1 0.01 td.prefab@1\n\
            10 InvokeHandler 5 0.31 BaseAIBrain.TickMovement ScientistBrain 0 0.1 0.01 sc.prefab@2\n\
            10 InvokeHandler 6 0.31 BaseEntity.NetworkPositionTick ScarecrowNPC 6 0.095 0.005 sc.prefab@2\n\
            14 InvokeHandler 4 0.4175 BaseAIBrain.TickMovement ScientistBrain 0 0.1 0.01 td.prefab@3";
        let ids: Vec<u64> = super::super::census::log_lines(log).into_iter().map(|l| l.1).collect();
        assert_eq!(ids, [9, 5, 5, 6, 6, 5]);
    }
}
