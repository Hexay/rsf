//! Rates after spawn: from FinishLoading to the client's DisconnectReason (or the last packet).
//! Two rates differ when one is zero or their ratio leaves [2/3, 3/2].

use rsf_net::Direction;

use crate::Diff;
use crate::session::Session;

const LABELS: &[&str] = &[
    "in Tick",
    "out EntityPosition(own)",
    "out EntityPosition(other)",
    "out Entities(own)",
    "out Entities(other)",
];

pub struct Rates {
    pub window: f64,
    pub per_s: Vec<(&'static str, f64)>,
}

pub fn rates(s: &Session) -> Option<Rates> {
    let start = s.through_spawn().len();
    let from = s.packets.get(start.checked_sub(1)?)?.t;
    let end = s
        .packets
        .iter()
        .rposition(|p| p.dir == Direction::ClientToServer && p.ty == "DisconnectReason")
        .unwrap_or(s.packets.len());
    let pkts = s.packets.get(start..end)?;
    let to = pkts.last()?.t;
    let window = to - from;
    if window <= 0.5 {
        return None;
    }
    let per_s = LABELS
        .iter()
        .map(|&l| {
            let n = pkts.iter().filter(|p| p.label == l).count();
            (l, n as f64 / window)
        })
        .collect();
    Some(Rates { window, per_s })
}

pub fn cadence(vanilla: &Session, ours: &Session) -> (Vec<Diff>, String) {
    let (Some(a), Some(b)) = (rates(vanilla), rates(ours)) else {
        return (
            vec![Diff::new(
                "cadence window",
                "a session has < 0.5 s after spawn".into(),
            )],
            String::new(),
        );
    };
    let mut table = format!(
        "{:<28} {:>10} {:>10}   (per second; windows {:.1} s / {:.1} s)\n",
        "", "vanilla", "ours", a.window, b.window
    );
    let mut out = Vec::new();
    for ((label, x), (_, y)) in a.per_s.iter().zip(&b.per_s) {
        table.push_str(&format!("{label:<28} {x:>10.2} {y:>10.2}\n"));
        let differs = if *x == 0.0 || *y == 0.0 {
            x != y
        } else {
            let r = y / x;
            !(2.0 / 3.0..=1.5).contains(&r)
        };
        if differs {
            out.push(Diff::new(
                format!("cadence {label}"),
                format!("vanilla {x:.2}/s, ours {y:.2}/s"),
            ));
        }
    }
    (out, table)
}
