//! The graph half of a node's ServerInit / DoServerDestroy overrides: rsf_io::life's ports.

use rsf_io::graph::Io;
use rsf_io::kind::Kind;
use rsf_io::life;

/// The class ServerInit overrides after the node joined the graph (before IOEntity.Spawn).
pub(super) fn server_init(io: &mut Io, id: u64) {
    match io.n(id).ty.as_str() {
        "ElectricSwitch" | "FluidSwitch" => life::switch_server_init(io, id),
        "SmartSwitch" => life::smart_switch_server_init(io, id),
        _ => {}
    }
    if matches!(io.n(id).kind, Kind::Battery(_)) {
        life::battery_server_init(io, id);
    }
}

/// The class PostServerLoad overrides after IOEntity's (`Init`), in net id order; a disk load only.
pub(super) fn post_server_load(io: &mut Io) {
    let ids: Vec<u64> = io.nodes.keys().copied().collect();
    for id in ids {
        match io.n(id).kind {
            Kind::PressButton(_) => life::press_post_server_load(io, id),
            Kind::Timer(_) => life::timer_post_server_load(io, id),
            _ => {}
        }
    }
}

/// The class DoServerDestroy overrides, after IOEntity's (`Shutdown`).
pub(super) fn do_server_destroy(io: &mut Io, id: u64) {
    match io.n(id).kind {
        Kind::Battery(_) => life::battery_do_server_destroy(io, id),
        Kind::Solar(_) => life::solar_do_server_destroy(io, id),
        _ => {}
    }
}
