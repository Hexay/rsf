use std::sync::mpsc;

use rsf_server::runtime::sim_thread;

#[test]
fn boot_panic_fails_spawn() {
    let r = sim_thread::spawn(|| -> u32 { panic!("no map") }, |_| {});
    assert_eq!(r.unwrap_err().to_string(), "sim boot panicked: no map");
}

#[test]
fn run_gets_the_sim_booted_on_its_thread() {
    let (tx, rx) = mpsc::channel();
    let boot = || std::thread::current().name().map(str::to_owned);
    let sim = sim_thread::spawn(boot, move |s| tx.send((s, std::thread::current().name().map(str::to_owned))).unwrap()).unwrap();
    sim.join().unwrap();
    let (booted_on, ran_on) = rx.recv().unwrap();
    assert_eq!(booted_on.as_deref(), Some("rsf-sim"));
    assert_eq!(ran_on, booted_on);
}
