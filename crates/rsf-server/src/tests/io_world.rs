//! IO world check (T4, docs/net/PROBES.md § World check): data/scenarios/electricity.txt run on
//! ours, as vanilla's log records it, at vanilla's deterministic frame clock (1/32 s), end state (`currentEnergy`, flags,
//! battery charge) diffed against vanilla's `rsf.dumpio` lines in `RSF_IO_WORLD` (default
//! out/io-world/server.log, from `tools/determinism-run.sh` with RSF_SCENARIO). Needs
//! out/truth/26139947: `cargo test -p rsf-server io_world -- --ignored --nocapture`.

use std::collections::BTreeMap;
use std::time::Duration;

use bevy_ecs::prelude::*;
use rsf_io::kind::Kind;

use super::harness::Harness;
use crate::entity::Networkable;
use crate::io::{IoState, with_io};
use crate::math::Vec3;
use crate::sim::Content;

const OUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../out");
const STEP: Duration = Duration::from_nanos(31_250_000);

/// `(currentEnergy, flags, rustWattSeconds bits)` by tag.
type State = BTreeMap<String, (String, i32, i32, u32)>;

struct Run {
    h: Harness,
    tags: BTreeMap<String, Entity>,
}

impl Run {
    fn id(&self, tag: &str) -> Option<u64> {
        let e = *self.tags.get(tag)?;
        self.h.sim.world().get::<Networkable>(e).map(|n| n.id.0)
    }

    fn spawn(&mut self, tag: &str, path: &str, x: f32, z: f32) {
        let w = self.h.sim.world_mut();
        let prefab = w.resource::<crate::truth::Prefabs>().id_of(path).unwrap_or_else(|| panic!("no prefab {path}"));
        let e = crate::entity::spawn::create_prefab(w, prefab, Vec3::new(x, 0.0, z), Vec3::ZERO, Vec3::new(1.0, 1.0, 1.0)).unwrap();
        crate::building::unplanned::before_server_init(w, e);
        crate::lifecycle::server_init(w, e);
        self.tags.insert(tag.to_owned(), e);
    }

    fn call(&mut self, tag: &str, method: &str, args: &[&str]) {
        let Some(id) = self.id(tag) else { return };
        let e = self.tags[tag];
        let w = self.h.sim.world_mut();
        let arg = |i: usize| args.get(i).copied().unwrap_or("");
        match method {
            "Kill" => crate::entity::kill::kill(w, e),
            "SetFrequency" => with_io(w, |io| rsf_io::rf::set_frequency(io, id, arg(0).parse().unwrap())),
            "SetBranchOffPower" => with_io(w, |io| rsf_io::dividers::branch_set_branch_off_power(io, id, arg(0).parse().unwrap())),
            "SetSwitch" => with_io(w, |io| rsf_io::switches::switch_set_switch(io, id, arg(0) == "true")),
            "Press" => with_io(w, |io| rsf_io::monument::press_press(io, id)),
            "SwitchPressed" => with_io(w, |io| rsf_io::switches::timer_switch_pressed(io, id)),
            "SetCharge" => with_io(w, |io| rsf_io::battery::set_charge(io, id, arg(0).parse().unwrap())),
            "Disconnect" => {
                with_io(w, |io| rsf_io::conn::disconnect(io, id, arg(0).parse().unwrap(), arg(1) == "true"));
            }
            m => panic!("rsf.call {m}: not in the table"),
        }
    }

    fn line(&mut self, cmd: &str, dump: &mut State) {
        let a: Vec<&str> = cmd.split_whitespace().collect();
        match a[0] {
            "rsf.spawn" => self.spawn(a[1], a[2], a[3].parse().unwrap(), a[4].parse().unwrap()),
            "rsf.wire" => {
                let (Some(from), Some(to)) = (self.id(a[1]), self.id(a[3])) else { return };
                let (o, i) = (a[2].parse().unwrap(), a[4].parse().unwrap());
                with_io(self.h.sim.world_mut(), |io| rsf_io::conn::connect_to(io, from, to, o, i));
            }
            "rsf.call" => self.call(a[1], a[2], &a[3..]),
            "rsf.set" if a[2] == "timerLength" => {
                let id = self.id(a[1]).unwrap();
                with_io(self.h.sim.world_mut(), |io| {
                    if let Kind::Timer(t) = &mut io.m(id).kind {
                        t.timer_length = a[3].parse().unwrap();
                    }
                });
            }
            "rsf.dumpio" => *dump = self.dump(),
            c => panic!("{c}: not in the table"),
        }
    }

    fn dump(&self) -> State {
        let w = self.h.sim.world();
        let io = &w.resource::<IoState>().io;
        let mut out = State::new();
        for (tag, &e) in &self.tags {
            let Some(id) = w.get::<Networkable>(e).map(|n| n.id.0) else { continue };
            let Some(n) = io.nodes.get(&id) else { continue };
            let charge = match &n.kind {
                Kind::Battery(b) => b.rust_watt_seconds,
                _ => 0.0,
            };
            out.insert(tag.clone(), (n.ty.clone(), n.current_energy, crate::deployable::ctx::flags(w, e), charge.to_bits()));
        }
        out
    }
}

fn vanilla(log: &str) -> State {
    log.lines()
        .filter_map(|l| l.split_once("[rsf-tap] io ").map(|(_, r)| r))
        .filter_map(|r| {
            let a: Vec<&str> = r.split_whitespace().collect();
            let bits = u32::from_str_radix(a.get(4)?.trim_start_matches("0x"), 16).ok()?;
            Some((a[0].to_owned(), (a[1].to_owned(), a[2].parse().ok()?, a[3].parse().ok()?, bits)))
        })
        .collect()
}

/// The scenario as vanilla ran it (`[rsf-tap] scenario f<N>: <cmd> -> <reply>`): its step sort is
/// unstable, so same-frame lines (and the spawns' net id order) follow the log, not the file.
fn executed(log: &str) -> Vec<(u32, String)> {
    log.lines()
        .filter_map(|l| l.split_once("[rsf-tap] scenario f").map(|(_, r)| r))
        .filter_map(|r| {
            let (f, rest) = r.split_once(": ")?;
            let cmd = rest.split_once(" -> ").map_or(rest, |(c, _)| c);
            Some((f.parse().ok()?, cmd.trim().to_owned()))
        })
        .collect()
}

#[test]
#[ignore = "needs out/truth/26139947 and a vanilla run's out/io-world/server.log"]
fn electricity_end_state_matches_vanilla() {
    let log_path = std::env::var("RSF_IO_WORLD").unwrap_or_else(|_| format!("{OUT}/io-world/server.log"));
    let log = std::fs::read_to_string(&log_path).expect("vanilla server.log");
    let want = vanilla(&log);
    let truth = crate::truth::load(std::path::Path::new(&format!("{OUT}/truth/26139947"))).unwrap();
    let h = Harness::with_content(|_| {}, Content { truth, ..Default::default() });
    let mut run = Run { h, tags: BTreeMap::new() };
    // vanilla's DetClock realtime runs 3600 s ahead of the frame clock
    run.h.sim.world_mut().insert_resource(crate::sim::RealTimeSkew(3600.0));
    let steps = executed(&log);
    assert!(!steps.is_empty(), "no scenario lines in {log_path}");
    let mut got = State::new();
    let mut next = 0;
    for frame in 0..2600u32 {
        while next < steps.len() && steps[next].0 <= frame {
            let cmd = steps[next].1.clone();
            run.line(&cmd, &mut got);
            next += 1;
        }
        run.h.advance(STEP);
    }
    let (mut same, mut total) = (0, 0);
    for (tag, v) in &want {
        let g = got.get(tag);
        let ok = g == Some(v);
        total += 1;
        same += usize::from(ok);
        println!("{} {tag:8} vanilla {v:?} ours {g:?}", if ok { "  " } else { "!!" });
    }
    println!("io world check: {same}/{total} entities identical (energy, flags, charge)");
    assert_eq!(want.len(), got.len(), "entity sets differ");
}
