//! Opens every bundle in a Rust client install, parses every SerializedFile and (unless
//! `--no-parse`) every object through its type tree, then prints a one-screen summary.
//! Usage: rsf-assets-scan [<Bundles dir>] [--no-parse | --verify-typed | --verify-crunch |
//! --array-check <out dir> | --dump-trees <ids> | --shaders [--material <substr>] |
//! --prefab <path> [--fields <n>] | --behaviour <script> [--fields <n>] |
//! --scripts <A,B> | --sky | --items [--truth <items.json>] | --root-scripts <a,b> |
//! --terrain <scene> | --lift <prefab> --lift-out <file> | --unsaved <prefabs.json> --unsaved-out <file> |
//! --npc-zones <file> | --npc-shooting <file> | --spawner-paths <file> |
//! --cargo-prefabs <file> | --train-prefabs <file> | --animators <prefab> --animators-out <file> |
//! --conversations <conversations.json> --conversations-out <file>]

mod animators;
mod biome_choice;
mod cargo_prefabs;
mod conversations;
mod dump;
mod items;
mod lift;
mod npc_shooting;
mod npc_zones;
mod prefab_dump;
mod report;
mod scripts;
mod shaders;
mod shared_curves;
mod sky_dump;
mod spawner_paths;
mod stats;
mod terrain_dump;
mod textures;
mod train_prefabs;
mod unsaved;
mod verify;

use report::BundleRow;
use rsf_assets::{Bundle, Section, install};
use stats::Stats;
use std::error::Error;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

/// Objects per work item handed to a worker thread.
const CHUNK: usize = 2048;

struct Opened {
    name: String,
    bytes: u64,
    bundle: Bundle,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("rsf-assets-scan: {e}");
            ExitCode::FAILURE
        }
    }
}

const TAKES_VALUE: &[&str] = &[
    "--dump-trees",
    "--array-check",
    "--material",
    "--prefab",
    "--fields",
    "--behaviour",
    "--scripts",
    "--truth",
    "--root-scripts",
    "--terrain",
    "--lift",
    "--lift-out",
    "--unsaved",
    "--unsaved-out",
    "--npc-zones",
    "--npc-shooting",
    "--spawner-paths",
    "--cargo-prefabs",
    "--train-prefabs",
    "--animators",
    "--animators-out",
    "--conversations",
    "--conversations-out",
];

fn value_of<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
    let i = args.iter().position(|a| a == flag)?;
    Some(args.get(i + 1).map_or("", String::as_str))
}

fn open_all(dir: &Path) -> Result<Vec<Opened>, Box<dyn Error>> {
    let mut out = Vec::new();
    for path in install::bundles_under(dir)? {
        let bundle = Bundle::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let name = path
            .strip_prefix(dir)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        out.push(Opened {
            name,
            bytes: std::fs::metadata(&path)?.len(),
            bundle,
        });
    }
    Ok(out)
}

fn run() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let parse = !args.iter().any(|a| a == "--no-parse");
    let dump: Option<Vec<i32>> = value_of(&args, "--dump-trees")
        .map(|l| l.split(',').filter_map(|c| c.parse().ok()).collect());
    let dir = args
        .iter()
        .enumerate()
        .find(|(i, a)| {
            !a.starts_with("--") && (*i == 0 || !TAKES_VALUE.contains(&args[i - 1].as_str()))
        })
        .map(|(_, a)| PathBuf::from(a))
        .or_else(install::client_bundles)
        .ok_or("no Rust client install found (Steam app 252490); pass its Bundles dir")?;
    println!("scanning {}", dir.display());
    if let Some(prefabs) = value_of(&args, "--unsaved") {
        let out = value_of(&args, "--unsaved-out").ok_or("--unsaved needs --unsaved-out <file>")?;
        return unsaved::run(&dir, prefabs, out);
    }
    if args.iter().any(|a| a == "--prefab-refs") {
        return prefab_dump::refs(&dir);
    }
    if let Some(prefab) = value_of(&args, "--prefab") {
        let chars = value_of(&args, "--fields").map_or(Ok(400), str::parse)?;
        return prefab_dump::run(&dir, &prefab.to_ascii_lowercase(), chars);
    }
    if let Some(script) = value_of(&args, "--behaviour") {
        let chars = value_of(&args, "--fields").map_or(Ok(4000), str::parse)?;
        return prefab_dump::behaviours(&dir, &script.to_ascii_lowercase(), chars);
    }
    if let Some(prefab) = value_of(&args, "--lift") {
        return lift::run(&dir, prefab, value_of(&args, "--lift-out").ok_or("--lift needs --lift-out <file>")?);
    }
    if let Some(out) = value_of(&args, "--npc-zones") {
        return npc_zones::run(&dir, out);
    }
    if let Some(out) = value_of(&args, "--npc-shooting") {
        return npc_shooting::run(&dir, out);
    }
    if let Some(out) = value_of(&args, "--spawner-paths") {
        return spawner_paths::run(&dir, out);
    }
    if let Some(out) = value_of(&args, "--cargo-prefabs") {
        return cargo_prefabs::run(&dir, out);
    }
    if let Some(out) = value_of(&args, "--train-prefabs") {
        return train_prefabs::run(&dir, out);
    }
    if let Some(prefab) = value_of(&args, "--animators") {
        let out = value_of(&args, "--animators-out").ok_or("--animators needs --animators-out <file>")?;
        return animators::run(&dir, &prefab.to_ascii_lowercase(), out);
    }
    if let Some(dump) = value_of(&args, "--conversations") {
        let out = value_of(&args, "--conversations-out").ok_or("--conversations needs --conversations-out <file>")?;
        return conversations::run(&dir, dump, out);
    }
    if let Some(list) = value_of(&args, "--scripts") {
        return scripts::run(&dir, &list.split(',').collect::<Vec<_>>());
    }
    if args.iter().any(|a| a == "--items") {
        return items::run(&dir, value_of(&args, "--truth"));
    }
    if let Some(paths) = value_of(&args, "--root-scripts") {
        return items::root_scripts(&dir, paths);
    }
    if let Some(scene) = value_of(&args, "--terrain") {
        return terrain_dump::run(&dir, scene);
    }
    if args.iter().any(|a| a == "--sky") {
        return sky_dump::run(&dir);
    }
    if args.iter().any(|a| a == "--shaders") {
        let dump = value_of(&args, "--material").map(str::to_ascii_lowercase);
        return shaders::run(&dir, dump.as_deref());
    }

    let start = Instant::now();
    let opened = open_all(&dir)?;
    let mut sections: Vec<(usize, Section<'_>)> = Vec::new();
    let mut section_errors = vec![0usize; opened.len()];
    for (bi, o) in opened.iter().enumerate() {
        for (node, res) in Section::all(&o.bundle) {
            match res {
                Ok(s) => sections.push((bi, s)),
                Err(e) => {
                    eprintln!("{}: {}: {e}", o.name, node.name);
                    section_errors[bi] += 1;
                }
            }
        }
    }
    let open_secs = start.elapsed().as_secs_f64();
    if let Some(classes) = dump {
        dump::print(&sections, &classes);
        return Ok(());
    }
    let bundles: Vec<&Bundle> = opened.iter().map(|o| &o.bundle).collect();
    if args.iter().any(|a| a == "--verify-typed") {
        return verify::run(&bundles, &sections);
    }
    if args.iter().any(|a| a == "--verify-crunch") {
        return textures::verify_crunch(&bundles, &sections);
    }
    if let Some(dir) = value_of(&args, "--array-check") {
        return textures::array_check(&bundles, &sections, Path::new(dir));
    }

    let items: Vec<(usize, Range<usize>)> = sections
        .iter()
        .enumerate()
        .flat_map(|(si, (_, s))| {
            let n = s.sf.objects.len();
            (0..n)
                .step_by(CHUNK)
                .map(move |a| (si, a..(a + CHUNK).min(n)))
        })
        .collect();
    let per_bundle = scan(&opened, &sections, &items, parse)?;

    let mut total = Stats::default();
    let mut rows = Vec::with_capacity(opened.len());
    for (bi, (o, stats)) in opened.iter().zip(per_bundle).enumerate() {
        total.merge(&stats);
        rows.push(BundleRow {
            name: o.name.clone(),
            bytes: o.bytes,
            sections: sections.iter().filter(|(b, _)| *b == bi).count(),
            section_errors: section_errors[bi],
            pad: o.bundle.dir.data_start - o.bundle.dir.info_end,
            stats,
        });
    }
    report::print(
        &rows,
        &total,
        open_secs,
        start.elapsed().as_secs_f64(),
        parse,
    );
    Ok(())
}

/// Runs every work item across all cores; returns stats per bundle.
fn scan(
    opened: &[Opened],
    sections: &[(usize, Section<'_>)],
    items: &[(usize, Range<usize>)],
    parse: bool,
) -> Result<Vec<Stats>, Box<dyn Error>> {
    let next = AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let worker = || {
        let mut local: Vec<Stats> = opened.iter().map(|_| Stats::default()).collect();
        while let Some((si, range)) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
            let (bi, s) = &sections[*si];
            for i in range.clone() {
                local[*bi].visit(&opened[*bi].bundle, s, i, &s.sf.objects[i], parse);
            }
        }
        local
    };
    let mut out: Vec<Stats> = opened.iter().map(|_| Stats::default()).collect();
    std::thread::scope(|sc| -> Result<(), Box<dyn Error>> {
        let handles: Vec<_> = (0..threads).map(|_| sc.spawn(worker)).collect();
        for h in handles {
            let local = h.join().map_err(|_| "scan worker panicked")?;
            out.iter_mut().zip(&local).for_each(|(o, l)| o.merge(l));
        }
        Ok(())
    })?;
    Ok(out)
}
