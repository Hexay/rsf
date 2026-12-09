use super::Rec;

/// EnvSync's `dateTime` as vanilla networked it (`ServerToClient` Entities of `packets`, warped
/// unix seconds), each value once at its first send, with the index in `frames` of vanilla's
/// frame then (`anchor`: warped − `Time.time`, `warp::wall_offsets`' first offset). Pins
/// `clock_ticks.tod` (rsf_server::metabolism::tod_phase).
pub fn tod_samples<'a>(recs: &[Rec], packets: impl Iterator<Item = (f64, &'a rsf_net::Packet)>, anchor: f64) -> Vec<(u32, i64)> {
    let frame = frame_of(recs, anchor);
    let mut out: Vec<(u32, i64)> = Vec::new();
    for (t, dt) in date_times(packets) {
        if let Some(k) = frame(t)
            && !out.iter().any(|&(_, v)| v == dt)
        {
            out.push((k, dt));
        }
    }
    out
}

/// The index in `frames` (pre-roll included) of vanilla's frame at warped time `t`.
fn frame_of(recs: &[Rec], anchor: f64) -> impl Fn(f64) -> Option<u32> {
    let mut tts = Vec::new();
    for r in recs.iter().filter(|r| r.clock == "frames") {
        let Some(tt) = r.tt else { continue };
        let mut t = f64::from(f32::from_bits(tt));
        for (i, &d) in r.dts.iter().enumerate() {
            if i > 0 {
                t += f64::from(f32::from_bits(d));
            }
            tts.push(t);
        }
    }
    let pre = super::pre_roll::len(recs);
    move |t| {
        let k = tts.partition_point(|&tt| tt <= t - anchor);
        (k > 0).then(|| u32::try_from(k - 1).unwrap_or(u32::MAX).saturating_add(pre))
    }
}

/// Container temperature samples this far apart (s) are one player's consecutive inventory ticks.
const TICK_GAP: (f64, f64) = (0.08, 0.12);
/// A pair's temperature change must sit this close to a whole number of ToD steps.
const STEP_TOL: f64 = 0.15;
/// Seconds either side of a pair whose pairs set its local per-step increment.
const SLOPE_SPAN: f64 = 10.0;

/// ToD steps between consecutive inventory ticks of one player, from vanilla's probed
/// `PlayerInventory.UpdateContainer` main-container `temperature` (`currentTemperature`, which moves
/// in whole `TOD_Sky` steps): (frame, frame, steps). Pins `clock_ticks.tod_steps` (rsf_server
/// `tod_phase`). See docs/server/METABOLISM.md § Environment.
pub fn tod_steps(recs: &[Rec], probes: Option<&[crate::probes::Rec]>, anchor: f64) -> Vec<(u32, u32, i32)> {
    const STEP: f64 = 1.0 / 30.0;
    let Some(probes) = probes else { return Vec::new() };
    let frame = frame_of(recs, anchor);
    let samples: Vec<(f64, f64)> = probes
        .iter()
        .filter(|r| r.f == "PlayerInventory.UpdateContainer" && r.v.get("type").and_then(serde_json::Value::as_i64) == Some(0))
        .filter_map(|r| Some((r.t, f64::from(crate::probes::f32_of(r.v.get("temperature")?)?))))
        .collect();
    let pairs: Vec<(f64, f64, f64, f64)> = samples
        .iter()
        .enumerate()
        .filter_map(|(j, &(tj, vj))| {
            let near: Vec<&(f64, f64)> = samples[..j]
                .iter()
                .filter(|(ti, vi)| (TICK_GAP.0..=TICK_GAP.1).contains(&(tj - ti)) && (vj - vi).abs() < 0.005)
                .collect();
            // two candidates: two players at near-equal temperatures, the pairing is ambiguous
            let [&(ti, vi)] = near[..] else { return None };
            Some((ti, tj, vj - vi, (tj - ti) / STEP))
        })
        .collect();
    let mut out = Vec::new();
    for &(ti, tj, dv, steps_t) in &pairs {
        let mut slopes: Vec<f64> = pairs.iter().filter(|p| (p.0 - ti).abs() <= SLOPE_SPAN).map(|p| p.2 / p.3).collect();
        slopes.sort_by(f64::total_cmp);
        let inc = slopes[slopes.len() / 2];
        if inc.abs() < 1e-5 {
            continue;
        }
        let n = dv / inc;
        let whole = n.round();
        if (n - whole).abs() > STEP_TOL || (whole - steps_t).abs() > 1.5 {
            continue;
        }
        if let (Some(ki), Some(kj)) = (frame(ti), frame(tj)) {
            out.push((ki, kj, whole as i32));
        }
    }
    out
}

/// [`tod_samples`] on the pins' clock (send time − `origin`), for captures without `frames`.
pub fn tod_times<'a>(packets: impl Iterator<Item = (f64, &'a rsf_net::Packet)>, origin: f64) -> Vec<(f64, i64)> {
    let mut out: Vec<(f64, i64)> = Vec::new();
    for (t, dt) in date_times(packets) {
        if !out.iter().any(|&(_, v)| v == dt) {
            out.push((t - origin, dt));
        }
    }
    out
}

/// EnvSync's `engineTime` (`realtimeSinceStartup` at the snapshot, a wall clock) by its
/// snapshot's `time`, as f32 bits, each pair once. Pins `clock_ticks.engine_times`
/// (rsf_server::entity::save's `engine_time`).
pub fn engine_times<'a>(packets: impl Iterator<Item = (f64, &'a rsf_net::Packet)>) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = Vec::new();
    for (_, p) in packets {
        let rsf_net::Packet::Entities(e) = p else { continue };
        let (Some(env), Some(b)) = (e.entity.environment.as_ref(), e.entity.base_entity.as_deref()) else { continue };
        let pair = (b.time.to_bits(), env.engine_time.to_bits());
        if !out.contains(&pair) {
            out.push(pair);
        }
    }
    out
}

fn date_times<'a>(packets: impl Iterator<Item = (f64, &'a rsf_net::Packet)>) -> impl Iterator<Item = (f64, i64)> {
    packets.filter_map(|(t, p)| match p {
        rsf_net::Packet::Entities(e) => e.entity.environment.as_ref().map(|env| (t, env.date_time)),
        _ => None,
    })
}
