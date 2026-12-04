use super::Rec;

/// EnvSync's `dateTime` as vanilla networked it (`ServerToClient` Entities of `packets`, warped
/// unix seconds), each value once at its first send, with the index in `frames` of vanilla's
/// frame then (`anchor`: warped − `Time.time`, `warp::wall_offsets`' first offset). Pins
/// `clock_ticks.tod` (rsf_server::metabolism::tod_phase).
pub fn tod_samples<'a>(recs: &[Rec], packets: impl Iterator<Item = (f64, &'a rsf_net::Packet)>, anchor: f64) -> Vec<(u32, i64)> {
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
    let mut out: Vec<(u32, i64)> = Vec::new();
    for (t, dt) in date_times(packets) {
        let k = tts.partition_point(|&tt| tt <= t - anchor);
        if k > 0 && !out.iter().any(|&(_, v)| v == dt) {
            out.push((u32::try_from(k - 1).unwrap_or(u32::MAX).saturating_add(pre), dt));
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
