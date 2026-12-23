//! Every method the sources schedule on `InvokeHandler` has an action, or a reason in
//! `CADENCE_ONLY`: a scheduled name nobody handles comes due and does nothing (the car lock's
//! 900 s lockout never ended that way). Names from the sources (`invoke_scan`), actions by running
//! each name through the real handler.

use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

use bevy_ecs::prelude::*;

use super::invoke_scan;
use crate::entity::invoke_actions::CADENCE_ONLY;
use crate::entity::invoke_handler::{InvokeAction, InvokeHandler, Key};
use crate::entity::invoke_tick::late_update;

/// Whether the handler has an action for `method`: it runs on a bare entity, so a body that panics
/// for want of a resource has been reached.
fn handled(method: &'static str) -> bool {
    let mut w = World::new();
    w.insert_resource(crate::sim::SimTime::default());
    w.insert_resource(InvokeHandler::default());
    let sender = w.spawn_empty().id();
    w.resource_mut::<InvokeHandler>().queue_add(InvokeAction { key: Key::named(sender, method), id: 1, initial: 0.0, repeat: -1.0, random: 0.0 });
    let ran = catch_unwind(AssertUnwindSafe(|| late_update::<InvokeHandler>(&mut w)));
    ran.is_err() || w.resource::<InvokeHandler>().unhandled.is_empty()
}

fn sources() -> invoke_scan::Sources {
    invoke_scan::Sources::read(&Path::new(env!("CARGO_MANIFEST_DIR")).join(".."))
}

/// The requests rsf-io makes that the server has no arm for; the fns that queue them have no caller there.
const IO_OPEN: &[(&str, &str)] = &[
    ("ElectricGenerator.ForcePuzzleReset", "on InvokeHandler (spawn_group::invokes)"),
    ("PhoneController.WatchForDisconnects", "a display timer (deployable::media)"),
    ("ModularCarGarage.MoveLiftUp", "TODO: the car lift isn't wired"),
    ("ModularCarGarage.MoveLiftDown", "TODO: the car lift isn't wired"),
    ("FinishDestroyingChassis", "TODO: the car lift isn't wired"),
];

/// rsf-io's own handler: what it queues against `tick::run_invoke`, and what that hands the host
/// (`Io::host_invokes`) against `io::with_io_lent`.
#[test]
fn every_io_invoke_has_an_action() {
    let src = sources();
    let queued = src.reaching("rsf-io/src/invoke.rs", "queue", 2, true, &["rsf-io", "rsf-server/src/io"]);
    let run = [("rsf-io/src/tick.rs", "run_invoke"), ("rsf-io/src/device/virt.rs", "run_invoke")];
    let host = src.pushed("host_invokes");
    let hosted = [("rsf-server/src/io/mod.rs", "with_io_lent"), ("rsf-server/src/io/device.rs", "host_invoke")];
    let mut missing = Vec::new();
    for (scan, to) in [(queued, run), (host, hosted)] {
        let known: BTreeSet<String> = to.iter().flat_map(|(file, name)| src.arms(file, name)).collect();
        missing.extend(scan.unresolved.iter().map(|s| format!("{s}: the scan can't tell what it schedules")));
        let excused = |n: &str| IO_OPEN.iter().any(|r| r.0 == n);
        missing.extend(scan.names.iter().filter(|(n, _)| !known.contains(*n) && !excused(n)).map(|(n, file)| format!("{n} ({file}): no arm in {}", to[0].0)));
        missing.extend(known.iter().filter(|n| excused(n) && to == hosted).map(|n| format!("{n}: in IO_OPEN but has an arm")));
        eprintln!("{} names, {} arms", scan.names.len(), known.len());
    }
    assert!(missing.is_empty(), "{}", missing.join("\n"));
}

#[test]
fn every_scheduled_invoke_has_an_action() {
    let scan = sources().reaching("entity/invoke_handler.rs", "named", 1, false, &["rsf-server"]);
    assert!(!handled("Nobody.HandlesThis") && handled("TrainEngine.CheckForHazards"), "the probe tells them apart");
    let excused: BTreeSet<&str> = CADENCE_ONLY.iter().map(|r| r.0).collect();
    let mut missing: Vec<String> = scan.unresolved.iter().map(|s| format!("{s}: the scan can't tell what it schedules")).collect();
    for (name, file) in &scan.names {
        let ran = handled(name.clone().leak());
        if ran == excused.contains(name.as_str()) {
            missing.push(format!("{name} ({file}): {}", if ran { "in CADENCE_ONLY but has an action" } else { "no action" }));
        }
    }
    missing.extend(excused.iter().filter(|n| !scan.names.contains_key(**n)).map(|n| format!("{n}: in CADENCE_ONLY but never scheduled")));
    assert!(missing.is_empty(), "{} of {} scheduled invokes:\n{}", missing.len(), scan.names.len(), missing.join("\n"));
}
