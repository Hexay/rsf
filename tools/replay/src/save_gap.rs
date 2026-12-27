//! The window's save gap: vanilla serializes `window.sav` before the start marker and its end
//! save ≥ 1 frame after `save-end-<n>`, so its timers run longer than the window by both gaps.
//! Measured off the two saves' clocks, the replay holds the window shut that long after loading
//! and pins the save's realtime skew (docs/net/replay/STATEDIFF.md § World-state diff (Clocks)).

use rsf_proto::generated::protobuf::Entity as ProtoEntity;

/// A save's clocks: `harborCrane.time` (HarborCraneContainerPickup: `Time.time`) and
/// `environment.engineTime` (EnvSync: `realtimeSinceStartup`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Clocks {
    pub time: Option<f64>,
    pub real: Option<f64>,
}

pub fn clocks(entities: &[ProtoEntity]) -> Clocks {
    let first = |f: &dyn Fn(&ProtoEntity) -> Option<f32>| entities.iter().filter_map(f).find(|&t| t != 0.0).map(f64::from);
    Clocks {
        time: first(&|e| e.harbor_crane.as_deref().map(|h| h.time)),
        real: first(&|e| e.environment.as_deref().map(|env| env.engine_time)),
    }
}

/// Pins `clock_ticks.tod_end`: the save's `Time.time` (f32 bits) and `environment.dateTime`.
pub fn tod(entities: &[ProtoEntity]) -> Option<(u32, i64)> {
    let time = clocks(entities).time? as f32;
    entities.iter().find_map(|e| e.environment.as_deref()).map(|env| (time.to_bits(), env.date_time))
}

/// Seconds the window opens after the load:vanilla's clock between its two saves minus the
/// span ours covers between the window's origin and the save (`span`). `Time.time` when both
/// saves carry it, else realtime (which runs ahead through frames longer than `maximumDeltaTime`).
pub fn preroll(start: Clocks, end: Clocks, span: f64) -> Option<(f64, &'static str)> {
    let (d, clock) = match (start, end) {
        (Clocks { time: Some(s), .. }, Clocks { time: Some(e), .. }) => (e - s, "harborCrane.time"),
        (Clocks { real: Some(s), .. }, Clocks { real: Some(e), .. }) => (e - s, "environment.engineTime"),
        _ => return None,
    };
    Some(((d - span).max(0.0), clock))
}

/// Vanilla's start save on the capture's unix clock: the last ClockTap record of a frame at or
/// before the save's `Time.time` (`start.time`). Calls after it and before the start mark run in
/// ours' preroll (social2-lootcountdowns-s23: a loot refresh 0.54 s before the mark).
pub fn save_unix(clocks: &[crate::clock_ticks::Rec], start: Clocks) -> Option<f64> {
    let save = start.time? as f32;
    clocks.iter().filter(|r| r.tt.is_some_and(|tt| f32::from_bits(tt) <= save)).map(|r| r.t).max_by(f64::total_cmp)
}

/// How far a save's realtime runs ahead of its `Time.time` (`rsf_server::sim::RealTimeSkew`).
pub fn real_skew(c: Clocks) -> Option<f64> {
    Some(c.real? - c.time?)
}

/// The server args that start ours on the start save's clocks (`rsf.clock`, `rsf.realclock`).
pub fn boot_args(start: Clocks) -> Vec<String> {
    let Some(time) = start.time else {
        return Vec::new();
    };
    let mut args = vec!["+rsf.clock".to_owned(), time.to_string()];
    if let Some(real) = start.real {
        args.extend(["+rsf.realclock".to_owned(), real.to_string()]);
    }
    args
}

#[cfg(test)]
mod tests {
    use rsf_proto::generated::protobuf::{Environment, HarborCrane};

    use super::*;

    fn rec(crane: Option<f32>, engine: Option<f32>) -> ProtoEntity {
        ProtoEntity {
            harbor_crane: crane.map(|time| Box::new(HarborCrane { time, ..Default::default() })),
            environment: engine.map(|engine_time| Box::new(Environment { engine_time, ..Default::default() })),
            ..Default::default()
        }
    }

    #[test]
    fn a_saves_sky_clock_goes_with_its_time() {
        let mut env = rec(None, Some(381.25));
        env.environment.iter_mut().for_each(|e| e.date_time = 7);
        assert_eq!(tod(&[rec(Some(294.5), None), env.clone()]), Some((294.5f32.to_bits(), 7)));
        assert_eq!(tod(&[env]), None, "on no Time.time");
    }

    #[test]
    fn the_gap_is_vanillas_clock_between_saves_beyond_the_window() {
        let start = clocks(&[rec(None, Some(287.5)), rec(Some(0.0), None), rec(Some(201.0), None)]);
        let end = clocks(&[rec(Some(294.5), None), rec(None, Some(381.25))]);
        assert_eq!(start, Clocks { time: Some(201.0), real: Some(287.5) });
        assert_eq!(preroll(start, end, 93.0), Some((0.5, "harborCrane.time")));
        assert_eq!(real_skew(end), Some(86.75));
        assert_eq!(boot_args(start), ["+rsf.clock", "201", "+rsf.realclock", "287.5"]);
        let real = |t| Clocks { time: None, real: Some(t) };
        assert_eq!(preroll(real(287.5), real(381.0), 93.0), Some((0.5, "environment.engineTime")));
        assert_eq!(real_skew(real(381.0)), None);
        assert!(boot_args(real(287.5)).is_empty());
        assert_eq!(preroll(Clocks::default(), end, 93.0), None);
    }
}
