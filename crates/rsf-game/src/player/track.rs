//! Prediction vs the server's view of us. The server's echo of our position lags by the round
//! trip plus a server frame, so the error that matters is the distance from the echo to the
//! nearest point of our recent predicted path (`lagged`), not to where we are now (`now`).
//! `--track-log <csv>` writes every sample (10 Hz).

use super::LocalPlayer;
use crate::net::LiveSession;
use crate::net::entities::EntityFeed;
use bevy::prelude::*;
use rsf_physics::{Vec3, v3};
use std::collections::VecDeque;
use std::io::Write;
use std::path::PathBuf;

const SAMPLE_EVERY: f32 = 0.1;
/// How much predicted path the echo is matched against.
const HISTORY_SECONDS: f32 = 1.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct Sample {
    pub now: f32,
    pub lagged: f32,
}

#[derive(Resource)]
pub struct Tracker {
    log: Option<std::io::BufWriter<std::fs::File>>,
    history: VecDeque<(f32, Vec3)>,
    next_sample: f32,
    pub samples: Vec<Sample>,
    pub last: Sample,
}

impl Tracker {
    pub fn new(path: Option<PathBuf>) -> Self {
        let log = path.and_then(|p| match std::fs::File::create(&p) {
            Ok(f) => {
                let mut w = std::io::BufWriter::new(f);
                _ = writeln!(
                    w,
                    "t,pred_x,pred_y,pred_z,server_x,server_y,server_z,err_now,err_lagged,grounded,\
                     ducking,corrections,ticks"
                );
                Some(w)
            }
            Err(e) => {
                warn!("--track-log {}: {e}", p.display());
                None
            }
        });
        Self {
            log,
            history: VecDeque::new(),
            next_sample: 0.0,
            samples: Vec::new(),
            last: Sample::default(),
        }
    }

    /// Mean, p95 and max of the lag-compensated error over every sample.
    pub fn summary(&self) -> String {
        let mut e: Vec<f32> = self.samples.iter().map(|s| s.lagged).collect();
        e.sort_by(f32::total_cmp);
        let q = |f: f32| {
            e.get(((e.len() as f32 - 1.0) * f) as usize) // as-ok: client tooling
                .copied()
                .unwrap_or(0.0)
        };
        let mean = e.iter().sum::<f32>() / e.len().max(1) as f32;
        let now_max = self.samples.iter().map(|s| s.now).fold(0.0, f32::max);
        format!(
            "tracking: {} samples, lag-compensated error mean {mean:.3} m p95 {:.3} max {:.3}; \
             raw error max {now_max:.3} m",
            e.len(),
            q(0.95),
            q(1.0)
        )
    }
}

fn dist(a: Vec3, b: Vec3) -> f32 {
    (a - b).length()
}

pub fn record_tracking(
    time: Res<Time<Real>>,
    lp: Res<LocalPlayer>,
    feed: Res<EntityFeed>,
    session: Option<Res<LiveSession>>,
    mut tr: ResMut<Tracker>,
) {
    let t = time.elapsed_secs();
    let (Some(body), Some(own)) = (lp.body, feed.own_entity()) else {
        tr.history.clear();
        return;
    };
    tr.history.push_back((t, body.feet));
    while tr
        .history
        .front()
        .is_some_and(|(at, _)| t - at > HISTORY_SECONDS)
    {
        tr.history.pop_front();
    }
    if t < tr.next_sample {
        return;
    }
    tr.next_sample = t + SAMPLE_EVERY;
    let server = v3(own.pos.x, own.pos.y, own.pos.z);
    let now = dist(server, body.feet);
    let lagged = tr
        .history
        .iter()
        .map(|(_, p)| dist(server, *p))
        .fold(now, f32::min);
    let s = Sample { now, lagged };
    tr.last = s;
    tr.samples.push(s);
    let ticks = session.map_or(0, |s| s.0.status().ticks);
    if let Some(w) = tr.log.as_mut() {
        let p = body.feet;
        _ = writeln!(
            w,
            "{t:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{:.3},{now:.3},{lagged:.3},{},{:.2},{},{ticks}",
            p.x,
            p.y,
            p.z,
            server.x,
            server.y,
            server.z,
            u8::from(body.grounded),
            body.ducking,
            feed.correction_count
        );
        _ = w.flush();
    }
}
