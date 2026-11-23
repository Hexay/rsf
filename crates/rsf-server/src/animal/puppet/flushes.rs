//! Deliveries on vanilla's update flushes for captures without gather records: [`pin_to_flushes`].

use std::collections::HashMap;

use super::{Event, Puppet, delivers};
use crate::gather::pins::SpawnPins;

/// A step's stamp and its flush's bounds come through different clock shifts (rounding ~1e-7 s);
/// send frames are ≥ 3.9 ms apart.
const EPS: f64 = 1e-5;

/// The pins' time of the step that runs the flush first sent at `first`: the replay's packet delay
/// (`frame_lag`) later, as the client packets vanilla read before it arrive (vehicles4-helispawn-s27
/// conn 1: a Tick 0.9 ms before the flush landed 0.1 ms after it, its player's update a flush late).
pub(crate) fn step_of(pins: &SpawnPins, first: f64) -> f64 {
    first + pins.clocks.frame_lag
}

/// Each delivery stamped inside one of its viewer's update flushes (`rsf.pins`
/// `update_flushes_by_user`) moves to that flush's step ([`step_of`]), the step `entity::admission` admits
/// the viewer in, so the flush and its deliveries share one step as on the frame grid
/// ([`super::pin_to_frames`]); an NPC root's snapshot at a moved stamp moves with it. Viewers with
/// pinned update frames keep them. Returns the moved steps' own stamps, ascending.
pub(super) fn pin_to_flushes(list: &mut [Puppet], pins: &SpawnPins) -> Vec<f64> {
    let mut stamps = Vec::new();
    for a in list {
        let mut moved: HashMap<u64, f64> = HashMap::new();
        for (t, ev) in a.events.iter_mut() {
            let Event::Step(s) = ev else { continue };
            if !delivers(s) || s.join || s.tt.is_some() || pins.update_frames.contains_key(&s.viewer) {
                continue;
            }
            let Some(f) = pins.update_flushes.get(&s.viewer).and_then(|fl| flush_of(fl, *t)).map(|f| step_of(pins, f)) else { continue };
            if f != *t {
                moved.insert(t.to_bits(), f);
                *t = f;
                stamps.push(s.t);
            }
        }
        if moved.is_empty() {
            continue;
        }
        for (t, ev) in a.events.iter_mut() {
            if let (Event::Snap(..), Some(&f)) = (&*ev, moved.get(&t.to_bits())) {
                *t = f;
            }
        }
        a.events.make_contiguous().sort_by(|x, y| x.0.total_cmp(&y.0));
    }
    stamps.sort_by(f64::total_cmp);
    stamps
}

/// The first send of the flush in `flushes` (`[first, last]`, ascending) holding stamp `t`.
fn flush_of(flushes: &[[f64; 2]], t: f64) -> Option<f64> {
    let k = flushes.partition_point(|f| f[0] <= t + EPS);
    let f = flushes.get(k.checked_sub(1)?)?;
    (t <= f[1] + EPS).then_some(f[0])
}
