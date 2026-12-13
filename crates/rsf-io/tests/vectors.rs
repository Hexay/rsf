//! Every vanilla vector under data/vectors whose fn this crate ports must pass bit for bit
//! (docs/net/PROBES.md § Vectors). `cargo test -p rsf-io --test vectors -- --nocapture` prints the table.
//! Each capture with its own probe set has its own directory (a vector's callees are those its
//! capture probed): data/vectors (electricity), data/vectors/io-queues, io-logic, io-devices and
//! io-kinetic, io-climate (Climate getters: `vector::climate`, needs truth weather.json),
//! io-biofuel (item definitions from truth items.json), io-powergrid (`vector::powergrid`),
//! io-devices2 (`crate::device` classes), io-hopper, io-crude, io-purifier (ConsiderConnectedTo), io-oil (oil pump warm-up), io-treatment (WaterTreatmentWaterCatcher), io-liquid (slot-0 getters), io-tank (WaterTreatmentWaterTank), io-fridge (RespawnableLootFridge, server/fridge's capture), io-broadcast (WaterTreatmentFlowRateBroadcast.Refresh), io-strobe (StrobeLight enable), io-reconnect (a generator wired after another's kill), io-phone (Telephone same-state SetPhoneState), io-persist-load (PressButton/TimerSwitch PostServerLoad, a disk load).

use std::collections::HashSet;
use std::path::Path;

use rsf_io::vector::IoPort;
use rsf_io::vector::climate::ClimatePort;
use rsf_io::vector::powergrid::PowergridPort;
use rsf_vectors::Vector;
use rsf_vectors::check::{Observed, Port};
use serde_json::Value;

#[test]
fn vectors() {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |p| {
        if !p.payload().downcast_ref::<String>().is_some_and(|s| s.starts_with(rsf_io::kind::UNPORTED)) {
            hook(p)
        }
    }));
    if rsf_vectors::board::leg(Ok(&Both(ClimatePort::load(), PowergridPort, IoPort))) {
        return;
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/vectors");
    let mut fails = 0;
    let dirs = match std::env::var_os("RSF_IO_VECTORS").or_else(|| std::env::var_os("RSF_VECTORS_DIR")) {
        // one directory only (a scratch copy of a few .jsonl files, a private capture's vectors)
        Some(d) => vec![d.into()],
        None => vec![root.clone(), root.join("io-queues"), root.join("io-logic"), root.join("io-devices"), root.join("io-kinetic"), root.join("io-climate"), root.join("io-biofuel"), root.join("io-powergrid"), root.join("io-gearbox"), root.join("io-devices2"), root.join("io-hopper"), root.join("io-crude"), root.join("io-purifier"), root.join("io-oil"), root.join("io-treatment"), root.join("io-liquid"), root.join("io-tank"), root.join("io-fridge"), root.join("io-broadcast"), root.join("io-strobe"), root.join("io-reconnect"), root.join("io-phone"), root.join("io-persist-load")],
    };
    for dir in dirs {
        if !dir.is_dir() {
            continue;
        }
        let port = Both(ClimatePort::load(), PowergridPort, IoPort);
        let rep = rsf_vectors::check::run_dir(&dir, &port).unwrap_or_else(|e| panic!("{e}"));
        println!("== {}\n{}", dir.display(), rep.render());
        rep.outcomes_to_env();
        fails += rep.per_fn.iter().map(|(f, c)| c.fail.saturating_sub(known_gap(f))).sum::<usize>();
    }
    assert_eq!(fails, 0, "vector failures (tables above)");
}

/// The Climate getters' port, the powergrid arithmetic's, then the IO graph's.
struct Both(ClimatePort, PowergridPort, IoPort);

impl Port for Both {
    fn run(&self, v: &Vector, probed: &HashSet<String>) -> Option<Result<Observed, String>> {
        self.0.run(v, probed).or_else(|| self.1.run(v, probed)).or_else(|| self.2.run(v, probed))
    }
    fn ignored(&self, ty: &str, field: &str) -> bool {
        self.2.ignored(ty, field)
    }
    fn unordered_calls(&self, f: &str) -> bool {
        self.2.unordered_calls(f)
    }
    fn normalize_static(&self, key: &str, v: &Value) -> Value {
        self.2.normalize_static(key, v)
    }
    fn normalize_field(&self, ty: &str, field: &str, v: &Value) -> Value {
        self.2.normalize_field(ty, field, v)
    }
}

/// Fails allowed per fn for state not modelled yet (research/io-handover.md § Live queue).
fn known_gap(_f: &str) -> usize {
    0
}
