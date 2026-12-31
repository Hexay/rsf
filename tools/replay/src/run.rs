//! The default subcommand: one capture's session(s) replayed against rsf-server (usage in main.rs).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use capdiff::session::{self, Select};
use rsf_server::config::{DEFAULT_COLLIDERS, DEFAULT_TRUTH};

use crate::server::{LogSink, ServerOpts};
use crate::{MAP, SAVE, allow, decay_ticks, draws, flame_ticks, frames, impact_tags, inject, inputs, life, loot_ticks, multi, outside, plan, probe_report, probes_gen, report, server, warp, write};

/// Flags that take no value.
const SWITCHES: [&str; 3] = ["fast", "console", "wide"];

struct Args {
    capture: String,
    flags: Vec<(String, String)>,
}

impl Args {
    fn parse() -> Result<Self, String> {
        let mut it = std::env::args().skip(1);
        let mut capture = None;
        let mut flags = Vec::new();
        while let Some(a) = it.next() {
            match a.strip_prefix("--") {
                Some(k) if SWITCHES.contains(&k) => flags.push((k.to_owned(), "true".to_owned())),
                Some(k) => flags.push((k.to_owned(), it.next().ok_or(format!("--{k} needs a value"))?)),
                None => capture = Some(a),
            }
        }
        Ok(Self {
            capture: capture.ok_or("usage: see tools/replay/src/main.rs")?,
            flags,
        })
    }

    fn get(&self, k: &str) -> Option<&str> {
        self.flags.iter().rev().find(|f| f.0 == k).map(|f| f.1.as_str())
    }

    fn path(&self, k: &str, default: &str) -> PathBuf {
        PathBuf::from(self.get(k).unwrap_or(default))
    }
}

pub fn run(sink: &LogSink) -> Result<bool, String> {
    let a = Args::parse()?;
    if a.capture == "probes-gen" {
        return probes_gen::main(&a.flags).map(|()| true);
    }
    let colliders = a.get("colliders").unwrap_or(DEFAULT_COLLIDERS);
    let mut opts = ServerOpts {
        map: a.path("map", MAP),
        save: a.path("save", SAVE),
        truth: a.path("truth", DEFAULT_TRUTH),
        colliders: (!colliders.eq_ignore_ascii_case("none")).then(|| colliders.into()),
        extra: a.get("server").map_or(Vec::new(), |s| s.split_whitespace().map(str::to_owned).collect()),
    };
    // The in-process server's world loads while the recording is read and the pins are built.
    if a.get("fast").is_some()
        && let Ok(cfg) = server::config(&opts, None, Path::new(""))
    {
        rsf_server::runtime::preload(&cfg);
    }
    let default_names = format!("{DEFAULT_TRUTH}/stringpool.json");
    let inputs::Inputs { names, mut clocks, mut rand, mut aim, mut recs, mut marks, mut spawns } = inputs::load(&a.capture, a.get("names").unwrap_or(&default_names))?;
    let allow_path = a.get("allow").unwrap_or("data/replay-allow.toml");
    let allow = if Path::new(allow_path).exists() { allow::AllowList::load(allow_path)? } else { allow::AllowList::default() };
    let which = a.get("session").unwrap_or("last");
    let (from, to) = (a.get("from-mark"), a.get("to-mark"));
    let several = which == "all" || which.contains(',') || from.is_some() || to.is_some();
    // a single life's pins carry no tags, so a spin could go to another throw
    if several {
        crate::throw_spins::add(&mut rand, &recs, &names);
    }
    let warp = warp::Warp::for_capture(&clocks, a.get("warp") != Some("false"));
    let wall = warp::wall_offsets(&clocks);
    recs.iter_mut().filter_map(|r| r.frame.as_mut()).for_each(|f| f.start = warp.frame_start(f));
    recs.iter_mut().map(|r| &mut r.t).chain(marks.iter_mut().map(|m| &mut m.t)).chain(rand.iter_mut().map(|r| &mut r.t)).chain(aim.iter_mut().map(|r| &mut r.t)).chain(clocks.iter_mut().map(|r| &mut r.t)).chain(spawns.iter_mut().map(|s| &mut s.t)).for_each(|t| *t = warp.at(*t));
    if a.get("frames") != Some("false") {
        frames::derive(&mut recs, &clocks);
    }
    let loot = loot_ticks::derive(&a.capture, &clocks, &rand, |t| warp.at(t));
    draws::tag_derived_loot(&mut rand, &loot);
    impact_tags::tag(&mut rand, &recs, &names);
    crate::shop_runs::add_rolls(&mut rand, &spawns);
    let flames = flame_ticks::derive(&a.capture, &clocks, |t| warp.at(t));
    clocks.extend([loot, decay_ticks::derive(&a.capture, &clocks, |t| warp.at(t)), flames].concat());
    let out = a.path("out", "out/replay/latest");
    std::fs::create_dir_all(&out).map_err(|e| format!("{}: {e}", out.display()))?;
    let probes = probe_report::setup(&a.capture, a.get("probes"), &warp);
    if let Some(p) = &probes {
        opts.extra.extend(p.server_args());
    }
    let until = a.get("until").map(str::parse::<f64>).transpose().map_err(|e| format!("--until: {e}"))?;
    let console = match a.get("server-log") {
        Some(p) => {
            let log = std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))?;
            let items = opts.truth.join("items.json");
            let items = std::fs::read_to_string(&items).map_err(|e| format!("{}: {e}", items.display()))?;
            Some((log, inject::item_ids(&items)?))
        }
        None => None,
    };
    if several {
        if a.get("fast").is_none() {
            return Err("several sessions or a marker window replay in lockstep only (--fast)".into());
        }
        let pins = a.get("pins") != Some("false");
        let replies = a.get("console").is_some();
        let probes = probes.as_ref();
        let mut cx = multi::Cx { names: &names, allow: &allow, opts: &opts, out: &out, sink, pins, console: console.as_ref(), replies, probes, aim: &aim, spawns: &spawns, clocks, wall: &wall };
        let save_end = a.get("save-end").map(|p| (Path::new(p), a.get("save-mark")));
        return multi::run(&mut cx, recs, &marks, &rand, &multi::Selection { which, from, to, until, save_end });
    }
    if a.get("save-end").is_some() {
        return Err("--save-end needs a marker window or several sessions".into());
    }
    let plan = plan::build(session::select(&recs, Select::parse(which)?, &names)?, &names)?;
    drop(recs);
    let census = report::census(&plan.session, &names);
    let mut text = report::census_text(&census);
    for l in &plan.lives {
        _ = std::fmt::Write::write_fmt(
            &mut text,
            format_args!("life {}: spawn {:?} yaw {:.1}, {:.3}..{:.3}s ({})\n", l.index, l.spawn, l.yaw, l.finish_loading, l.end, l.end_reason),
        );
    }
    let lives: Vec<_> = match a.get("life").unwrap_or("1") {
        "all" => plan.lives.clone(),
        n => {
            let n: usize = n.parse().map_err(|e| format!("--life: {e}"))?;
            vec![plan.lives.get(n.wrapping_sub(1)).cloned().ok_or(format!("no life {n}"))?]
        }
    };
    let saved: HashSet<u64> = rsf_server::world::sav::load(&opts.save)
        .map_err(|e| e.to_string())?
        .entities
        .iter()
        .filter_map(|e| e.base_networkable.as_ref().map(|n| n.uid.0))
        .collect();
    let mut clean = true;
    let mut reports = Vec::new();
    let (mut probe_json, mut outside_json) = (Vec::new(), Vec::new());
    for life in &lives {
        let pin_spots = a.get("pins") != Some("false");
        let injects = console
            .as_ref()
            .map_or(Vec::new(), |(log, ids)| inject::from_server_log(log, ids, &plan, life));
        for j in &injects {
            tracing::info!("life {}: server console at {:.3}s: {}", life.index, j.t - life.finish_loading, j.command);
        }
        let cx = life::LifeCx {
            plan: &plan,
            names: &names,
            allow: &allow,
            opts: &opts,
            out: &out,
            sink,
            pin_spots,
            saved: &saved,
            injects: &injects,
            rand: &rand,
            aim: &aim,
            spawns: &spawns,
            fast: a.get("fast").is_some(),
            replies: a.get("console").is_some(),
        };
        let (r, remap) = life::replay_life(&cx, life, until)?;
        clean &= r.first_divergence.is_none() && r.kicked.is_none();
        text.push_str(&report::text(&r));
        let pairs = crate::paired::Pairs::from_net(remap.map.clone(), saved.clone());
        let found = outside::judge(&[outside::Member::of(plan.session.conn, &r)], &pairs);
        found.iter().for_each(|f| text.push_str(&outside::report::text(f)));
        outside_json.extend(found);
        if let Some(p) = &probes {
            let m = probe_report::Member { conn: plan.session.conn, user: plan.session.userid, report: &r, remap: &remap };
            probe_json.push(probe_report::compare(p, &out.join("probe.jsonl"), &out.join(format!("life{}-pins.json", life.index)), &[m], &Default::default(), &mut text)?.json);
        }
        reports.push(r);
    }
    let json = serde_json::json!({ "census": census, "lives": reports, "probes": probe_json, "outside": outside_json });
    write(&out.join("report.json"), &serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?)?;
    write(&out.join("report.txt"), &text)?;
    print!("{text}");
    println!("report: {}", out.join("report.txt").display());
    Ok(clean)
}
