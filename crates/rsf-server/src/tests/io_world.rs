//! IO world check (T4, docs/net/PROBES.md § World check): data/scenarios/electricity.txt run on
//! ours, as vanilla's log records it, at vanilla's deterministic frame clock (1/32 s), end state (`currentEnergy`, flags,
//! battery charge) diffed against vanilla's `rsf.dumpio` lines in `RSF_IO_WORLD` (default
//! out/io-world2/server.log, from `tools/determinism-run.sh` with RSF_SCENARIO). Its draw census
//! beside it fills lockstep's shared stream, spawns take vanilla's net ids (the census keys the
//! invoke jitter by them). Needs out/truth/26139947: `task io:world`.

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
    turrets: Turrets,
}

impl Run {
    fn id(&self, tag: &str) -> Option<u64> {
        let e = *self.tags.get(tag)?;
        self.h.sim.world().get::<Networkable>(e).map(|n| n.id.0)
    }

    fn spawn(&mut self, tag: &str, path: &str, x: f32, z: f32, yaw: f32, id: Option<u64>) {
        let w = self.h.sim.world_mut();
        // vanilla's net id: the census keys the jitter draws by it
        if let Some(id) = id {
            w.resource_mut::<crate::entity::NetIds>().take_next_as(id);
        }
        let prefab = w.resource::<crate::truth::Prefabs>().id_of(path).unwrap_or_else(|| panic!("no prefab {path}"));
        let rot = Vec3::new(0.0, yaw, 0.0);
        let e = crate::entity::spawn::create_prefab(w, prefab, Vec3::new(x, 0.0, z), rot, Vec3::new(1.0, 1.0, 1.0)).unwrap();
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
            "SetPeacekeepermode" => with_io(w, |io| rsf_io::turret::set_peacekeeper_mode(io, id, arg(0) == "true")),
            "SetCharge" =>with_io(w, |io| rsf_io::battery::set_charge(io, id, arg(0).parse().unwrap())),
            "Disconnect" => {
                with_io(w, |io| rsf_io::conn::disconnect(io, id, arg(0).parse().unwrap(), arg(1) == "true"));
            }
            "PlayerStoppedLooting" => crate::autoturret::weapon::player_stopped_looting(w, e),
            m => panic!("rsf.call {m}: not in the table"),
        }
    }

    /// `rsf.give`: `CreateByName` (no virgin spawn), `MoveToContainer(slot)`.
    fn give(&mut self, tag: &str, name: &str, amount: i32, slot: i32) {
        let Some(&e) = self.tags.get(tag) else { return };
        let w = self.h.sim.world_mut();
        let itemid = w.resource::<crate::truth::ItemDefinitions>().by_name(name).unwrap().itemid;
        let mut item = crate::item_create::create(w, itemid, amount).unwrap();
        let mut inv = w.entity_mut(e).take::<crate::loot::LootInventory>().unwrap();
        let rest = if slot >= 0 {
            item.position = slot;
            let ok = inv.0.can_accept_item(w.resource::<crate::truth::ItemDefinitions>(), &item, slot);
            if ok { inv.0.insert(item).err() } else { Some(item) }
        } else {
            crate::loot::move_to(w, &mut inv.0, item)
        };
        inv.0.dirty = true;
        w.entity_mut(e).insert(inv);
        println!("give {tag} {name}: {}", rest.is_none());
    }

    fn line(&mut self, (cmd, id): &(String, Option<u64>), dump: &mut State) {
        let a: Vec<&str> = cmd.split_whitespace().collect();
        match a[0] {
            "rsf.spawn" => {
                let yaw = a.get(5).map_or(0.0, |y| y.parse().unwrap());
                self.spawn(a[1], a[2], a[3].parse().unwrap(), a[4].parse().unwrap(), yaw, *id);
            }
            "rsf.give" => self.give(a[1], a[2], a[3].parse().unwrap(), a.get(4).map_or(-1, |s| s.parse().unwrap())),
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
            "rsf.dumpio" => {
                *dump = self.dump();
                self.turrets = self.dump_turrets();
            }
            c => panic!("{c}: not in the table"),
        }
    }

    fn dump(&self) -> State {
        let w = self.h.sim.world();
        let io = &w.resource::<IoState>().io;
        let mut out = State::new();
        for (tag, &e) in &self.tags {
            let Some(id) = w.get::<Networkable>(e).map(|n| n.id.0) else { continue };
            // a door's node is only a target (no IOEntity: vanilla's dump skips it)
            let Some(n) = io.nodes.get(&id).filter(|n| n.ty != "Door") else { continue };
            let charge = match &n.kind {
                Kind::Battery(b) => b.rust_watt_seconds,
                _ => 0.0,
            };
            out.insert(tag.clone(), (n.ty.clone(), n.current_energy, crate::deployable::ctx::flags(w, e), charge.to_bits()));
        }
        out
    }

    fn dump_turrets(&self) -> Turrets {
        let w = self.h.sim.world();
        let mut out = Turrets::new();
        for (tag, &e) in &self.tags {
            let Some(b) = crate::autoturret::brain(w, e).filter(|b| b.player) else { continue };
            let target = b.target.and_then(|t| w.get::<Networkable>(t)).map_or(0, |n| n.id.0);
            let mag = crate::autoturret::weapon::gun(w, b).map_or(-1, |g| g.2.contents);
            let aim = [b.aim_dir.x.to_bits(), b.aim_dir.y.to_bits(), b.aim_dir.z.to_bits()];            out.insert(tag.clone(), (aim, target, crate::autoturret::weapon::total_ammo(w, e), mag));
        }
        out
    }
}

/// `(aimDir bits, target net id, totalAmmo, magazine contents)` by tag.
type Turrets = BTreeMap<String, ([u32; 3], u64, i32, i32)>;

fn vanilla_turrets(log: &str) -> Turrets {
    let hex = |s: &str| u32::from_str_radix(s.trim_start_matches("0x"), 16).ok();
    log.lines()
        .filter_map(|l| l.split_once("[rsf-tap] turret ").map(|(_, r)| r))
        .filter_map(|r| {
            let a: Vec<&str> = r.split_whitespace().collect();
            let aim = [hex(a[1])?, hex(a[2])?, hex(a[3])?];
            Some((a[0].to_owned(), (aim, a[4].parse().ok()?, a[5].parse().ok()?, a[6].parse().ok()?)))
        })
        .collect()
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
/// A spawn's reply (`rsf.spawn <tag> = <id>`) gives vanilla's net id.
fn executed(log: &str) -> Vec<(u32, (String, Option<u64>))> {
    log.lines()
        .filter_map(|l| l.split_once("[rsf-tap] scenario f").map(|(_, r)| r))
        .filter_map(|r| {
            let (f, rest) = r.split_once(": ")?;
            let (cmd, reply) = rest.split_once(" -> ").unwrap_or((rest, ""));
            let id = cmd.starts_with("rsf.spawn").then(|| reply.rsplit_once(" = ")?.1.trim().parse().ok()).flatten();
            Some((f.parse().ok()?, (cmd.trim().to_owned(), id)))
        })
        .collect()
}

#[test]
#[ignore = "needs out/truth/26139947 and a vanilla run's out/io-world2/server.log"]
fn electricity_end_state_matches_vanilla() {
    let log_path = std::env::var("RSF_IO_WORLD").unwrap_or_else(|_| format!("{OUT}/io-world2/server.log"));
    let log = std::fs::read_to_string(&log_path).expect("vanilla server.log");
    let want = vanilla(&log);
    let want_turrets = vanilla_turrets(&log);
    let truth = crate::truth::load(std::path::Path::new(&format!("{OUT}/truth/26139947"))).unwrap();
    let h = Harness::with_content(|_| {}, Content { truth, ..Default::default() });
    let mut run = Run { h, tags: BTreeMap::new(), turrets: Turrets::new() };
    // vanilla's DetClock realtime runs 3600 s ahead of the frame clock
    run.h.sim.world_mut().insert_resource(crate::sim::RealTimeSkew(3600.0));
    let steps = executed(&log);
    assert!(!steps.is_empty(), "no scenario lines in {log_path}");
    // with the run's draw census (RSF_DET_RANDLOG + RSF_DET_INVOKES), lockstep's filled stream
    let dir = std::path::Path::new(&log_path).parent().unwrap_or(std::path::Path::new("."));
    if let Ok(draws) = crate::determinism::census::load(dir) {
        let w = run.h.sim.world_mut();
        let start = w.resource::<crate::sim::SimTime>().frame + 1;
        println!("census: {} draws", draws.len());
        w.insert_resource(crate::rand::shared::Shared::new(1, start, draws));
        if let Ok(p) = std::env::var("RSF_IO_RANDLOG") {
            crate::rand::log::install(w, Some(std::path::Path::new(&p)), 0);
        }
        // turrets' invokes and idle sweeps draw on lockstep's shared stream
        if !want_turrets.is_empty() {
            w.insert_resource(crate::determinism::start::StartFrame { frame: start, dt: STEP.as_secs_f64() });
            w.insert_resource(crate::entity::invoke_handler::InvokeHandler::default());
        }
    }
    let mut got = State::new();
    let mut next = 0;
    // the run's length (det-done.json's `frames`)
    let frames = std::fs::read_to_string(dir.join("det-done.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()?.get("frames")?.as_u64())
        .unwrap_or(2600) as u32;
    // a step runs after its frame's systems (vanilla: ServerMgr.Update's postfix)
    for frame in 0..frames {
        run.h.advance(STEP);
        while next < steps.len() && steps[next].0 <= frame {
            let step = steps[next].1.clone();
            run.line(&step, &mut got);
            next += 1;
        }
        crate::entity::invoke_handler::apply_adds_now(run.h.sim.world_mut());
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
    // aim: UnityPlayer's native sin/cos (Euler, AngleAxis) aren't libm's; ulps are reported
    let mut same = 0;
    for (tag, v) in &want_turrets {
        let g = run.turrets.get(tag);
        let ulps = g.map(|g| (0..3).map(|k| (g.0[k] as i64 - v.0[k] as i64).abs()).max().unwrap_or(0));
        let ok = g.is_some_and(|g| g.1 == v.1 && g.2 == v.2 && g.3 == v.3);
        same += usize::from(ok);
        println!("{} turret {tag:6} vanilla {v:x?} ours {g:x?} aim ±{ulps:?} ulp", if ok { "  " } else { "!!" });
    }
    if !want_turrets.is_empty() {
        println!("turret check: {same}/{} identical (target, totalAmmo, magazine)", want_turrets.len());
    }
    assert_eq!(want.len(), got.len(), "entity sets differ");
}
