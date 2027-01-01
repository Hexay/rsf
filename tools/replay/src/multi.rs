//! Several sessions in one lockstep sim (`--session all|<list>`, `--from-mark`/`--to-mark`):
//! one server, one capture, each connection diffed against vanilla's replies to it, one report
//! with per-connection results, totals and grouped causes. See docs/net/replay/SESSIONS.md § Several sessions.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;

use capdiff::names::Names;
use capdiff::session::{self, Mark, Select};
use rsf_net::tap::Record;
use serde_json::json;

use crate::server::{LogSink, ServerOpts};
use crate::{
    align, allow, causes, draws, end_save, group, idmap, inject, marks, multi_drive, multi_pins, outside, probe_report, probes_gen, report,
    save_gap, server, statediff, triage,
};

pub struct Cx<'a> {
    pub names: &'a Names,
    pub allow: &'a allow::AllowList,
    pub opts: &'a ServerOpts,
    pub out: &'a Path,
    pub sink: &'a LogSink,
    pub pins: bool,
    /// `--server-log` and the item ids: server-console gives, per member (`inject.rs`).
    pub console: Option<&'a (String, HashMap<String, Vec<i32>>)>,
    /// `--console`: ConsoleMessage replies compared (`replies.rs`).
    pub replies: bool,
    pub probes: Option<&'a probe_report::Setup>,
    pub aim: &'a [crate::aim_ticks::Rec],
    pub spawns: &'a [capdiff::session::Spawn],
    /// Owned: `run` drops them once the pins are written, before the server loads (hundreds of MB).
    pub clocks: Vec<crate::clock_ticks::Rec>,
    /// `warp::wall_offsets` of the unwarped records.
    pub wall: &'a [[f64; 2]],
}

pub struct Selection<'a> {
    pub which: &'a str,
    pub from: Option<&'a str>,
    pub to: Option<&'a str>,
    /// Seconds after the window's start (or the lead's FinishLoading) to stop at.
    pub until: Option<f64>,
    /// `--save-end` (vanilla's end-of-window save) and `--save-mark`.
    pub save_end: Option<(&'a Path, Option<&'a str>)>,
}

/// Returns whether no connection diverged.
pub fn run(cx: &mut Cx, recs: Vec<Record>, marks_: &[Mark], rand: &[draws::Rec], sel: &Selection) -> Result<bool, String> {
    let all_clocks = std::mem::take(&mut cx.clocks);
    let save = rsf_server::world::sav::load(&cx.opts.save).map_err(|e| e.to_string())?;
    let saved: HashSet<u64> = save.entities.iter().filter_map(|e| e.base_networkable.as_ref().map(|n| n.uid.0)).collect();
    let loaded = idmap::loaded_ids(&save.entities);
    let start_clocks = save_gap::clocks(&save.entities);
    let red_signals = crate::signal_pins::red(&save.entities, cx.names);
    let drones = crate::terrain_gate::drones(&save.entities, cx.names);
    let places = crate::unseen_moves::saved_places(&save.entities, cx.names);
    drop(save);
    let mut window = marks::window(marks_, sel.from, sel.to)?;
    let saved_at = window.0;
    let conns = group::conns(&recs, sel.which)?;
    let mut g = group::build(&recs, &conns, window, &saved, cx.names)?;
    let marked_end = window.1;
    if let Some(u) = sel.until {
        window.1 = Some(window.1.map_or(g.origin() + u, |e| e.min(g.origin() + u)));
        g = group::build(&recs, &conns, window, &saved, cx.names)?;
    }
    let seen_tts = crate::clock_ticks::frame_times::seen(&recs, &all_clocks);
    // freed before the boot, the replay's memory peak
    drop(recs);
    let mut text = String::new();
    for m in &g.members {
        let unsaved = m.preconnected && !m.plan.session.own_id.is_some_and(|u| saved.contains(&u));
        _ = writeln!(
            text,
            "conn {} (ours {}, user {}): {:.3}..{:.3}s{}{}{}, {} spawns pinned",
            m.plan.session.conn,
            m.guid,
            m.plan.session.userid,
            m.life.finish_loading,
            m.life.end,
            if m.preconnected { ", in game at the window's start" } else { "" },
            if m.awake { " (awake)" } else { "" },
            if unsaved { " — its player is NOT in the save: it joins as a new one (wrong --save?)" } else { "" },
            m.spawns.len()
        );
    }
    tracing::info!("{} sessions, pins' clock origin {:.3}", g.members.len(), g.origin());
    let capture = cx.out.join("ours.jsonl");
    let mut opts = cx.opts.clone();
    if g.windowed {
        opts.extra.extend(save_gap::boot_args(start_clocks));
    }
    let mut tod_end = None;
    let mut end_save = sel.save_end.map(|(vanilla, label)| {
        let label = label.map(str::to_owned).or_else(|| sel.to.map(|t| format!("save-{t}")));
        let mut es = end_save::EndSave::new(vanilla, cx.out, marks_, label, window);
        if let (Some(at), Ok(end)) = (es.at.filter(|_| g.windowed), rsf_server::world::sav::load(vanilla)) {
            tod_end = save_gap::tod(&end.entities);
            let end = save_gap::clocks(&end.entities);
            es.preroll = save_gap::preroll(start_clocks, end, at - g.origin());
            es.real_skew = save_gap::real_skew(end);
        }
        es
    });
    let mut kept = saved.iter().max().copied().unwrap_or(0);
    let mut unseen = HashSet::new();
    if cx.pins {
        let pins_path = cx.out.join("pins.json");
        let recs = cx.probes.map(probe_report::Setup::vanilla_recs).transpose()?;
        let draws_from = save_gap::save_unix(&all_clocks, start_clocks).filter(|_| g.windowed);
        let probe_bites = recs.as_ref().filter(|r| crate::probe_bites::probed(r)).map(|recs| {
            let mut b = crate::probe_bites::bites(recs, g.origin(), draws_from);
            b.extend(crate::probe_bites::eats(recs, g.origin(), draws_from));
            b
        });
        let notified_bites = recs.as_ref().map_or_else(Vec::new, |r| crate::bite_evidence::bites(r));
        let probed_despawns = recs.as_ref().map_or_else(Vec::new, |r| crate::saved::probed_despawns(r, g.origin(), &saved));
        // Markers without a uid (older captures): the live save's newest uid and any uid a probe
        // record names before the window bound it from below (unsaved spawns follow the save).
        let probed_before = recs.and_then(|r| crate::probe_spawns::last_uid_before(r, g.origin()));
        let uid_base = marks::uid_at(marks_, sel.from).or_else(|| sel.from.and(saved.iter().max().copied().max(probed_before)));
        let mut pins =multi_pins::build(&g, &saved, (rand, cx.aim, cx.spawns), cx.names, (sel.from.is_some(), uid_base), (probe_bites, notified_bites, probed_despawns), draws_from);
        if let Some((end, _)) = sel.save_end {
            multi_pins::spare_survivors(&mut pins, end);
        }
        let end_at = end_save.as_ref().and_then(|e| e.at);
        pins["unseen_moves"] = serde_json::json!(crate::unseen_moves::unseen_moves(&g.merged, &g.span, &places, saved_at));
        crate::signal_pins::pin(&mut pins, red_signals, sel.save_end.map(|(p, _)| (p, end_at)), g.origin(), cx.names);
        pins["standing"] = crate::standing::pins(&g, cx.names);
        if let Some(recs) = &recs {
            pins["metabolism_ticks_by_user"] = serde_json::json!(crate::probe_metabolism::ticks(recs, g.origin()));
            pins["velocity_dts_by_user"] = serde_json::json!(crate::probe_metabolism::velocity_dts(recs, g.origin()));
            crate::probe_fire::pin(&mut pins, recs, g.origin());
            crate::wounds::pin_probed(&mut pins, recs, g.origin());
            crate::probe_npc_hits::pin(&mut pins, recs, g.origin(), &crate::npc_hits::killers(&g, cx.names));
            crate::probe_npc_shots::pin(&mut pins, recs, g.origin());
            crate::probe_hurt::pin(&mut pins, recs, g.origin());
            crate::sleeper_runs::pin(&mut pins, recs, &g, cx.names);
            crate::vehicle_speeds::pin(&mut pins, recs, g.origin());
            crate::probe_grid::pin(&mut pins, recs, g.origin());
            crate::probe_stage_queue::pin(&mut pins, recs);
            crate::probe_bradley::pin(&mut pins, recs, g.origin());
            if crate::probe_conveyor::probed(recs) {
                pins["conveyor_frames"] = serde_json::json!(crate::probe_conveyor::stops(recs, g.origin()));
            }
            if let Some(world) = pins["world"].as_array_mut() {
                crate::probe_sinks::pin(world, recs, g.origin());
                crate::probe_held::pin(world, recs, &saved);
            }
            if let (Some(base), Some(world)) = (uid_base, pins["world"].as_array_mut()) {
                crate::probe_spawns::merge(world, recs, g.origin(), base, cx.names);
            }
        }
        let probed: HashSet<String> = pins["metabolism_ticks_by_user"].as_object().map(|m| m.keys().cloned().collect()).unwrap_or_default();
        pins["metabolism_rpc_ticks_by_user"] = serde_json::json!(crate::metab_cadence::ticks(&g, cx.names, &probed));
        pins["metabolism_sent_users"] = serde_json::json!(crate::metab_cadence::sent_users(&g, cx.names));
        if let (Some(base), Some(world)) = (uid_base, pins["world"].as_array_mut()) {
            crate::tap_spawns::merge(world, cx.spawns, &all_clocks, g.origin(), base, cx.names);
            let pre = crate::tap_spawns::pre_window(world, &saved, &all_clocks, g.origin(), cx.names);
            if !pre.is_empty() {
                tracing::info!("tap spawns: {} pre-window unsaved Gen2 animals pinned", pre.len());
                world.extend(pre.iter().filter_map(|p| serde_json::to_value(p).ok()));
                world.sort_by_key(|p| p["uid"].as_u64().unwrap_or(0));
            }
            let moved = crate::tap_spawns::seen_at_mark(world, &saved, &all_clocks, g.origin());
            if moved > 0 {
                tracing::info!("tap spawns: {moved} seen unsaved Gen2 animals booted at their start-mark pose");
            }
            crate::group_spawns::merge(world, cx.spawns, g.origin(), base, cx.names);
            let deep_sea = sel.save_end.map(|(end, _)| crate::tree_pins::merge(world, (&g.merged, &g.span), &saved, end, cx.names));
            multi_pins::bound_by_later_uids(world);
            let unseen = crate::unseen_ids::npcs(world, cx.spawns, g.origin(), base, cx.names);
            let taken = crate::unseen_ids::scientist_mods(world, cx.spawns, rand, g.origin());
            (pins["unseen_npcs"], pins["taken_ids"]) = (serde_json::json!(unseen), serde_json::json!(taken));
            pins["deep_sea"] = serde_json::json!(deep_sea.unwrap_or_default());
        }
        // Without vanilla's frames a spawn can't be told to precede the sends made inside it.
        let framed = uid_base.is_some() && all_clocks.iter().any(|r| r.clock == "frames");
        if let Some(npcs) = pins["npcs"].as_array_mut().filter(|_| framed) {
            crate::tap_spawns::time_npcs(npcs, cx.spawns, g.origin());
        }
        crate::rand_bites::pin(&mut pins, rand, &all_clocks, g.origin());
        let probed = recs.as_ref().filter(|r| crate::probe_bites::probed(r)).map(|r| crate::probe_bites::bites(r, g.origin(), None));
        crate::silent_bites::pin(&mut pins, &all_clocks, rand, g.origin(), probed.as_deref());
        let save_at = end_save.as_ref().and_then(|e| e.at);
        if let Some(at) = save_at {
            crate::vehicle_tracks::mark_moving_at_save(&mut pins["vehicle_tracks"], at - g.origin());
        }
        let clocks = crate::decay_ticks::anchor(&all_clocks, start_clocks.time, g.origin(), save_at);
        let mut ct = crate::clock_ticks::clock_ticks(&clocks, g.origin());
        let tts = ct.extra("frames").zip(ct.extra("frame_runs")).map_or_else(Vec::new, |(f, r)| crate::clock_ticks::frame_times::frame_times_pinned(f, r, seen_tts));
        if !tts.is_empty() {
            ct.set("frame_tts", serde_json::json!(tts));
        }
        crate::probe_relations::pin(&mut ct, recs, g.origin());
        let cond = crate::clock_ticks::livestock::at_mark(&all_clocks, sel.from);
        if !cond.is_empty() {
            ct.set(crate::clock_ticks::livestock::KIND, serde_json::json!(cond));
        }
        let cells = crate::clock_ticks::graze::at_mark(&all_clocks, sel.from);
        if !cells.is_empty() {
            ct.set(crate::clock_ticks::graze::KIND, serde_json::json!(cells));
        }
        if let Some(order) = crate::clock_ticks::fish::at_mark(&all_clocks, sel.from) {
            ct.set(crate::clock_ticks::fish::KIND, serde_json::json!(order));
        }
        crate::launches::apply(&mut pins, ct.kind("launch"), &saved);
        let own: Vec<(u64, u64)> = g.members.iter().filter_map(|m| Some((m.plan.session.own_id?, m.plan.session.userid))).collect();
        ct.set("save_rt_user", crate::clock_ticks::by_user(&ct.kind("save_rt"), own.iter().copied()));
        ct.set("until_user", crate::clock_ticks::by_user(&ct.kind("until"), own.iter().copied()));
        ct.set("wall", serde_json::json!(cx.wall));
        ct.set("frame_lag", serde_json::json!(crate::fast::LATENCY.as_secs_f64()));
        if let Some(w) = cx.wall.first() {
            ct.set("frame_origin", serde_json::json!(g.origin() - w[1]));
            pins["sync_sends"] = serde_json::json!(crate::sync_sends::sync_sends(&g.merged, w[1]));
        }
        crate::heartbeat::pin(&mut ct, recs, g.members.iter().map(|m| &m.plan.session), cx.names, &all_clocks, g.origin(), cx.wall.first().map(|w| w[1]));
        let s = &g.merged.session;
        let on_pins = |t: f64| s.start + t - g.origin();
        let mut read: Vec<[f64; 2]> = s.packets.iter().filter(|p| p.dir == rsf_net::Direction::ClientToServer).map(|p| [p.t, p.frame_t.unwrap_or(p.t)].map(on_pins)).collect();
        read.sort_by(|a, b| a[0].total_cmp(&b[0]));
        crate::inventory_runs::pin(&mut ct, recs, &all_clocks, g.origin(), &read);
        let sent = || s.packets.iter().filter(|p| p.dir == rsf_net::Direction::ServerToClient).filter_map(|p| Some((s.start + p.t, p.packet()?)));
        ct.set("tod", serde_json::json!(crate::clock_ticks::tod_samples(&all_clocks, sent(), cx.wall.first().map_or(0.0, |w| w[1]))));
        ct.set("tod_t", serde_json::json!(crate::clock_ticks::tod_times(sent(), g.origin())));
        if tod_end.is_some() {
            ct.set("tod_end", serde_json::json!(tod_end));
        }
        pins["inventory_frames_by_user"] = serde_json::json!(crate::inventory_runs::send_frames(&pins["inventory_ticks_by_user"], &all_clocks, g.origin()));
        let tod_steps = crate::clock_ticks::tod_steps(&all_clocks, recs, cx.wall.first().map_or(0.0, |w| w[1]));
        if !tod_steps.is_empty() {
            ct.set("tod_steps", serde_json::json!(tod_steps));
        }
        let engine_times = crate::clock_ticks::engine_times(sent());
        let steps = crate::clock_ticks::rt_steps(&all_clocks, &engine_times, start_clocks.time, &tts);
        if !steps.is_empty() {
            ct.set("rt_steps", serde_json::json!(steps));
        }
        ct.set("engine_times", serde_json::json!(engine_times));
        ct.set("terrain_checks", serde_json::json!(crate::terrain_gate::checks(&all_clocks, recs, &drones, g.origin())));
        ct.set("terrain_frames", serde_json::json!(crate::terrain_gate::frames(&all_clocks)));
        for k in ["draw_tags", "draw_tag_times"] {
            ct.set(k, pins.as_object_mut().and_then(|p| p.remove(k)).unwrap_or_else(|| serde_json::json!({})));
        }
        pins["uid_base"] = serde_json::json!(uid_base);
        let update_frames = crate::clock_ticks::realtime::update_frames(&all_clocks);
        if !update_frames.is_empty() {
            pins["update_frames_by_user"] = serde_json::json!(update_frames);
        }
        if all_clocks.iter().any(|r| r.clock == "frames" && r.tt.is_some()) {
            // the recorded frames give each run: rsf_server::clocks::grid::invoke_at
            pins.as_object_mut().map(|p| p.remove("group_switches_by_user"));
        }
        // Gotcha: `inject` sends a console's gives as the player's own, which shifts the count of theirs.
        if cx.console.is_some() {
            pins.as_object_mut().map(|p| p.remove("given_uids_by_user"));
        }
        kept = kept.max(multi_pins::alive_at_start(&pins));
        unseen = multi_pins::unseen(&pins, &saved);
        write(&pins_path, &multi_pins::to_string(&pins, &ct)?)?;
        opts.extra.extend(["+rsf.pins".into(), pins_path.display().to_string()]);
    }
    drop(all_clocks);
    g.drop_merged_packets();
    cx.sink.take();
    let started = std::time::Instant::now();
    let injects: Vec<Vec<inject::Inject>> = g
        .members
        .iter()
        .map(|m| cx.console.map_or(Vec::new(), |(log, ids)| inject::from_server_log(log, ids, &m.plan, &m.life)))
        .collect();
    let cfg = server::config(&opts, None, &capture)?;
    if let Some((s, clock)) = end_save.as_ref().and_then(|e| e.preroll) {
        let skew = end_save.as_ref().and_then(|e| e.real_skew).unwrap_or(0.0);
        _ = writeln!(text, "save gap: the window opens {s:.4}s after the load ({clock}); realtime − Time.time at the end save {skew:.4}s");
    }
    let outcome = multi_drive::run(cfg, &g, (&injects, kept), cx.names, cx.sink, end_save.as_mut())?;
    tracing::info!("{} sessions replayed in {:.1}s", g.members.len(), started.elapsed().as_secs_f64());
    let path = cx.out.join(statediff::IDMAP);
    let end_json = match &end_save {
        Some(es) => {
            let load = |p: &Path| rsf_server::world::sav::load(p).map(|s| s.entities).map_err(|e| format!("{}: {e}", p.display()));
            let saves = if es.vanilla.exists() { Some((load(&es.vanilla)?, load(&es.ours)?)) } else { None };
            let c = idmap::write(&path, &outcome.pairs, &loaded, saves.as_ref().map(|(v, o)| (&v[..], &o[..])))?;
            _ = writeln!(text, "end save ({}): ours {}, vanilla {}, idmap {} {c:?}", es.how, es.ours.display(), es.vanilla.display(), path.display());
            Some(es.json(&path, &c))
        }
        // no end save: the live pairs alone (regress send counts read them, regress/sendcount.rs)
        None => idmap::write(&path, &outcome.pairs, &loaded, None).map(|_| None)?,
    };
    let logs = cx.sink.take();
    let log_text: String = logs.iter().map(|l| format!("{:.6} {} {}: {}\n", l.t, l.level, l.target, l.message)).collect();
    write(&cx.out.join("server.log"), &log_text)?;
    let ours_recs = session::load(&capture.display().to_string())?;
    let mut reports = Vec::new();
    let mut prefabs = Vec::new();
    for (m, out) in g.members.iter().zip(&outcome.seats) {
        // Ours rejected the join (e.g. "already connected"): every action is missing, not a failed window.
        let ours = session::select(&ours_recs, Select::Conn(m.guid), cx.names).unwrap_or_else(|e| session::Session {
            conn: m.guid,
            start: m.plan.session.start,
            userid: m.plan.session.userid,
            own_id: None,
            packets: Vec::new(),
            notes: vec![format!("never in game on ours: {e}")],
        });
        let ours_start = if m.preconnected { outcome.origin } else { None };
        let sides =
            align::Sides { plan: &m.plan, ours: &ours, names: cx.names, logs: &logs, allow: cx.allow, ours_start, console: cx.replies };
        reports.push(align::life_report(&sides, &m.life, out, None)?);
        prefabs.push(causes::prefabs(&m.plan.session, cx.names));
    }
    let rows: Vec<_> = g.members.iter().zip(&reports).zip(&prefabs).map(|((m, r), p)| (m.plan.session.conn, r, p)).collect();
    let grouped = causes::group(&rows);
    let members: Vec<_> = g.members.iter().zip(&reports).map(|(m, r)| outside::Member::of(m.plan.session.conn, r)).collect();
    let outside = outside::judge(&members, &crate::paired::Pairs::read(&path, loaded)?);
    let mut clean = true;
    let mut conns_json = Vec::new();
    let (mut actions, mut differ, mut unmapped, mut payload) = (0, 0, 0, 0);
    for (((m, r), p), o) in g.members.iter().zip(&reports).zip(&prefabs).zip(&outside) {
        let first_cause = r.actions.iter().find(|a| a.differs()).map(|a| causes::key(a, p));
        clean &= r.first_divergence.is_none() && r.kicked.is_none();
        actions += r.actions.len();
        differ += r.actions.iter().filter(|a| a.differs()).count();
        unmapped += r.actions.iter().filter(|a| a.unmapped.is_some()).count();
        payload += r.actions.iter().filter(|a| a.unmapped.is_none() && a.payload.is_some()).count();
        _ = writeln!(text, "\n#### conn {} (user {}, ours {})", m.plan.session.conn, m.plan.session.userid, m.guid);
        text.push_str(&report::text(r));
        text.push_str(&outside::report::text(o));
        conns_json.push(json!({
            "conn": m.plan.session.conn,
            "userid": m.plan.session.userid,
            "start": m.plan.session.start,
            "ours_conn": m.guid,
            "preconnected": m.preconnected,
            "first_divergence": r.first_divergence,
            "first_cause": first_cause,
            "report": r,
            "outside": o,
        }));
    }
    let kicked = reports.iter().filter(|r| r.kicked.is_some()).count();
    _ = writeln!(text, "\n== totals: {} connections, {actions} actions, {differ} differ, {payload} payload≠, {unmapped} unmapped, {kicked} kicked", reports.len());
    for c in grouped.iter().take(20) {
        let why = match (c.key.reason.as_str(), c.upstream.first()) {
            (r, None) => r.to_owned(),
            ("-", Some((u, n))) => format!("upstream: {u} ({n})"),
            (r, Some((u, n))) => format!("{r}; upstream: {u} ({n})"),
        };
        _ = writeln!(text, "  {}× {} on {} — {why}", c.count, c.key.kind, c.key.target);
    }
    let outside = outside::report::total(&outside);
    text.push_str(&outside::report::total_text(&outside));
    let mut json = json!({
        "outside": outside,
        "mode": "multi",
        "window": { "start": window.0, "end": window.1, "from_mark": sel.from, "to_mark": sel.to,
                    "origin": g.origin(), "ours_origin": outcome.origin },
        "totals": { "connections": reports.len(), "actions": actions, "differ": differ, "payload": payload, "unmapped": unmapped, "kicked": kicked },
        "connections": conns_json,
        "causes": grouped,
    });
    if let Some(e) = end_json {
        json["end_save"] = e;
    }
    let mut first = HashMap::new();
    if let Some(p) = cx.probes {
        let members: Vec<_> = g
            .members
            .iter()
            .zip(&reports)
            .zip(&outcome.seats)
            .map(|((m, r), o)| probe_report::Member { conn: m.plan.session.conn, user: m.plan.session.userid, report: r, remap: &o.remap })
            .collect();
        let c = probe_report::compare(p, &cx.out.join("probe.jsonl"), &cx.out.join("pins.json"), &members, &unseen, &mut text)?;
        (json["probes"], first) = (c.json, c.first);
    }
    let rows: Vec<_> =
        g.members.iter().zip(&reports).zip(&prefabs).map(|((m, r), p)| triage::Row { conn: m.plan.session.conn, report: r, prefabs: p }).collect();
    let repro = |until: f64| triage::command(until, &cx.out.join("repro"));
    let mut causes = triage::group(&rows, &first, &probes_gen::locations(triage::LEDGER), g.origin(), &repro);
    // Vanilla's end save is at the marked end: a window cut short by --until has nothing to compare.
    let state = if window.1 == marked_end { statediff::section(&cx.opts.save, cx.out, cx.names, &mut text)? } else { None };
    if let Some(s) = state {
        causes.extend(triage::state(&s.groups, window.1.map_or(0.0, |e| triage::until(e, g.origin())), &repro));
        json["state"] = serde_json::to_value(&s).map_err(|e| e.to_string())?;
    }
    text.push_str(&triage::text(&causes));
    json["triage"] = serde_json::to_value(&causes).map_err(|e| e.to_string())?;
    if cx.replies {
        json["console"] = console_section(&mut text, &g.members.iter().map(|m| m.plan.session.conn).zip(&reports).collect::<Vec<_>>());
    }
    write(&cx.out.join("report.json"), &serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?)?;
    write(&cx.out.join("report.txt"), &text)?;
    print!("{text}");
    println!("report: {}", cx.out.join("report.txt").display());
    Ok(clean)
}

/// `--console`'s totals and causes: `{actions (with a reply on either side), differ, causes}`.
fn console_section(text: &mut String, reports: &[(u64, &align::LifeReport)]) -> serde_json::Value {
    let all = || reports.iter().flat_map(|(_, r)| &r.actions);
    let replied = all().filter(|a| !a.replies.is_empty()).count();
    let differ = all().filter(|a| a.replies.differs()).count();
    let causes = crate::replies::causes(reports.iter().map(|(c, r)| (*c, r.actions.as_slice())));
    _ = writeln!(text, "\n== console replies: {replied} actions with replies, {differ} differ");
    for c in causes.iter().take(20) {
        _ = writeln!(text, "  {}× {}", c.count, c.kind);
    }
    json!({ "actions": replied, "differ": differ, "causes": causes })
}

fn write(p: &Path, s: &str) -> Result<(), String> {
    std::fs::write(p, s).map_err(|e| format!("{}: {e}", p.display()))
}
