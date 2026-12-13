//! usage: invokers <checkout> [-v]
//! Per crate: ports, how many get an invoker, and why the rest don't (`-v`: every port).

use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(root) = args.first() else {
        eprintln!("usage: invokers <checkout> [-v]");
        std::process::exit(2);
    };
    let t = std::time::Instant::now();
    let all = match invokers::generate(Path::new(root)) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("invokers: {e}");
            std::process::exit(1);
        }
    };
    let took = t.elapsed();
    for g in &all {
        let stopped = g.ports.iter().filter(|p| p.blocked.is_some()).count();
        println!("== {}: {} ports, {} callable, {} lines generated", g.krate, g.ports.len(), g.ports.len() - stopped, g.source.lines().count());
        if args.iter().any(|a| a == "-v") {
            for p in &g.ports {
                println!("{}\t{}\t{}", p.tags.join(","), p.site, p.blocked.as_deref().unwrap_or("ok"));
            }
        }
    }
    let ports: Vec<_> = all.into_iter().flat_map(|g| g.ports).collect();
    for (w, n) in invokers::blocked(&ports).iter().take(40) {
        println!("{n:5}  {w}");
    }
    println!("generated in {:.2} s", took.as_secs_f64());
}
