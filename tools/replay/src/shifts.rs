//! Responses that land in another action's window on one side.

use crate::align::Action;

/// Actions this close on vanilla's clock form one burst for cancelling shifted responses.
const BURST: f64 = 0.05;

/// A response that lands in a neighbouring action's window on one side (actions milliseconds
/// apart) is not a difference: cancel extra(n)/missing(n±1) pairs, then across a burst — every
/// pair of actions within `BURST` of each other on vanilla's clock (a bot's back-to-back
/// commands, which vanilla answers in one frame and ours over several).
pub fn shift_neighbours(actions: &mut [Action]) {
    for n in 1..actions.len() {
        cancel_pair(actions, n - 1, n);
    }
    for n in 0..actions.len() {
        for m in n + 2..actions.len() {
            if actions[m].vanilla_t - actions[n].vanilla_t > BURST {
                break;
            }
            cancel_pair(actions, n, m);
        }
    }
}

fn cancel_pair(actions: &mut [Action], n: usize, m: usize) {
    let (a, b) = actions.split_at_mut(m);
    let (prev, next) = (&mut a[n], &mut b[0]);
    cancel(&mut prev.extra, &mut next.missing);
    cancel(&mut prev.missing, &mut next.extra);
    cancel(&mut prev.replies.extra, &mut next.replies.missing);
    cancel(&mut prev.replies.missing, &mut next.replies.extra);
}

/// Gotcha: roles are relative to each window's target, so the gun a `CLProject` targets is the
/// `held` entity of the player-targeted RPC next to it; across neighbours the two roles match.
fn same_across_windows(a: &str, b: &str) -> bool {
    a == b || a.replace("(held)", "(target)") == b.replace("(held)", "(target)")
}

pub fn cancel(a: &mut Vec<String>, b: &mut Vec<String>) {
    a.retain(|k| match b.iter().position(|x| same_across_windows(x, k)) {
        Some(i) => {
            b.remove(i);
            false
        }
        None => true,
    });
}
