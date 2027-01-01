//! SIGTERM (a service manager's stop) saves and exits like Ctrl+C. The server is a process of its own: this test
//! executable again, running only `serve`.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use rsf_server::conn::auth::DevAuth;
use rsf_server::runtime::STOP_HINT;
use rsf_server::testing::{write_synthetic_map, write_synthetic_truth};
use rsf_server::{RunningServer, ServerConfig};

const DIR: &str = "RSF_TEST_STOP_SIGNAL_DIR";

fn save_path(dir: &Path) -> PathBuf {
    dir.join("w.sav")
}

#[test]
#[ignore = "the server process of this file's other tests"]
fn serve() {
    let Some(dir) = std::env::var_os(DIR).map(PathBuf::from) else { return };
    tracing_subscriber::fmt().with_ansi(false).init();
    let mut cfg = ServerConfig::new(write_synthetic_map(&dir, 1000, 31337).unwrap());
    cfg.truth = write_synthetic_truth(&dir.join("truth")).unwrap();
    cfg.colliders = None;
    cfg.bind = "127.0.0.1:0".parse().unwrap();
    cfg.persist = Some(save_path(&dir));
    RunningServer::spawn(cfg, Box::new(DevAuth::default())).unwrap().run_until_stopped().unwrap();
}

fn signal(child: &Child, name: &str) {
    _ = Command::new("kill").args([name, &child.id().to_string()]).stderr(Stdio::null()).status().unwrap();
}

/// Runs the server in `dir` until it is up, then sends `name` until the process is gone; what it logged.
fn run_and_stop(dir: &Path, name: &str) -> String {
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "tests::stop_signal::serve", "--ignored", "--nocapture"])
        .env(DIR, dir)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines().map(Result::unwrap);
    let mut log: Vec<String> = Vec::new();
    while !log.last().is_some_and(|l| l.contains(STOP_HINT)) {
        log.push(lines.next().unwrap_or_else(|| panic!("the server never came up:\n{}", log.join("\n"))));
    }
    let rest = std::thread::spawn(move || lines.collect::<Vec<_>>());
    let status = loop {
        signal(&child, name);
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    log.extend(rest.join().unwrap());
    let log = log.join("\n");
    assert!(status.success(), "{name}: {status}\n{log}");
    log
}

#[test]
fn a_stop_signal_saves_and_a_second_one_does_not_cut_it() {
    for name in ["-TERM", "-INT"] {
        let dir = std::env::temp_dir().join(format!("rsf-stop{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        run_and_stop(&dir, name);
        let saved = rsf_server::world::sav::load(&save_path(&dir)).unwrap().entities.len();
        assert!(saved > 0);
        let log = run_and_stop(&dir, name);
        assert!(log.contains(&format!("w.sav: {saved} entities")), "the next start loads it:\n{log}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
