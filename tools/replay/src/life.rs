//! One life of one session replayed against a fresh rsf-server, real time or lockstep.

pub mod net_prefabs;
pub mod spawn_ids;

use std::collections::HashSet;
use std::path::Path;

use capdiff::names::Names;
use capdiff::session::{self, Select};

use crate::server::{self, LogSink, ServerOpts};
use crate::{
    align, allow, animals, bodies, draws, drive, fast, fire, impacts, inject, merges, npc_throws, npcs,
    phases, pins, plan, ticks, world, write,
};

pub struct LifeCx<'a> {
    pub plan: &'a plan::Plan,
    pub names: &'a Names,
    pub allow: &'a allow::AllowList,
    pub opts: &'a ServerOpts,
    pub out: &'a Path,
    pub sink: &'a LogSink,
    pub pin_spots: bool,
    /// Net ids of the .sav's entities.
    pub saved: &'a HashSet<u64>,
    pub injects: &'a [inject::Inject],
    pub rand: &'a [draws::Rec],
    pub aim: &'a [crate::aim_ticks::Rec],
    pub spawns: &'a [capdiff::session::Spawn],
    pub fast: bool,
    /// `--console` (`replies.rs`).
    pub replies: bool,
}

fn life_pins(cx: &LifeCx, life: &plan::Life) -> serde_json::Value {
    let LifeCx { plan, names, .. } = *cx;
    let mut world = world::runtime_world(plan, life, cx.saved, names);
    world::apply_spawn_records(&mut world, cx.spawns, plan, life);
    let impacts = impacts::impacts(plan, life, names);
    let merges = merges::merges(plan, life, names, &impacts.iter().map(|i| i.uid).collect());
    let npcs = npcs::npcs(plan, life, cx.saved, names);
    let inventory_ticks = ticks::inventory_ticks(plan, life, names);
    let mut pins = serde_json::json!({
        "spots": pins::bonus_spots(plan, life, names),
        "world": world.world,
        "gone": world.gone,
        "hosted": world.hosted,
        "gives": pins::gives(plan, life, names),
        "consumes": pins::consumes(plan, life, names),
        "launches": pins::launches(plan, life, names),
        "fireballs": fire::fireballs(plan, life, names),
        "draws": draws::for_life(cx.rand, plan, life, None),
        "ballista_ticks": crate::aim_ticks::for_life(cx.aim, plan, life),
        "ballista_sends": crate::aim_ticks::sends(cx.aim, plan, life, names),
        "animals": animals::animals(plan, life, names, &Default::default()),
        "lookups": pins::lookups(plan, life, names),
        "despawns": pins::despawns(plan, life),
        "impacts": impacts,
        "item_tracks": crate::item_tracks::item_tracks(plan, life, names, cx.saved),
        "bodies": bodies::bodies(plan, life, names),
        "thrown_bodies": bodies::thrown(plan, life, names),
        "fixed_grid": bodies::fixed_grid(plan, life, names),
        "game_lag": bodies::game_lag(plan, life, names),
        "inventory_ticks": inventory_ticks,
        "inventory_periods": ticks::inventory_period(&inventory_ticks).map(|p| vec![[inventory_ticks[0], p]]).unwrap_or_default(),
        "start_health": { (plan.session.userid.to_string()): [plan::spawn_health(plan, life).filter(|_| !life.dead)] },
        "start_metabolism": { (plan.session.userid.to_string()): [plan::spawn_metabolism(plan, life).filter(|_| !life.dead)] },
        "merges": merges,
        "update_phases_by_user": phases::by_user_of_life(plan, life),
        "subscription_passes_by_user": crate::sub_passes::by_user_of_life(plan, life),
        "npc_throws": npc_throws::throws(plan, life, cx.saved, names, &npcs),
        "npcs": npcs,
    });
    pins["animals"]["eggs"] = serde_json::json!(crate::eggs::eggs(plan, life, cx.saved, names));
    pins["warm_caches"] = serde_json::json!(crate::warm_caches::warm_caches(plan));
    let (view, missions) = crate::player_state::player_state(plan);
    (pins["player_view_angles"], pins["player_missions"]) = (serde_json::json!(view), serde_json::json!(missions));
    pins["player_points"] = serde_json::json!(crate::player_state::points_of_interest(plan, life.finish_loading, names));
    pins["accepted_missions"] =serde_json::json!(crate::player_state::accepted_missions(plan));
    pins["clan_last_seen"] = serde_json::json!(crate::player_state::clan_last_seen(plan, names));
    let spawned = spawn_ids::spawn_ids(plan, life).into_iter().map(|(_, a, id)| (a, id));
    pins["spawn_ids"] = serde_json::json!(spawned.collect::<Vec<_>>());
    let mut prefabs = std::collections::BTreeMap::new();
    net_prefabs::net_prefabs(plan, &mut prefabs);
    pins["net_prefabs"] = serde_json::json!(prefabs);
    let rest = crate::rest_pins::of_life(plan, life);
    pins["at_rest"] = rest["at_rest"].clone();
    pins["rest_unproven"] = rest["rest_unproven"].clone();
    pins["plant_ticks"] = serde_json::json!(crate::plant_ticks::plant_ticks(plan, plan.session.start + life.finish_loading));
    pins["chicken_ticks"] = serde_json::json!(crate::chicken_ticks::chicken_ticks(plan, plan.session.start + life.finish_loading));
    pins
}

pub fn replay_life(cx: &LifeCx, life: &plan::Life, until: Option<f64>) -> Result<(align::LifeReport, crate::remap::Remap), String> {
    let LifeCx { plan, names, allow, opts, out, sink, .. } = *cx;
    let capture = out.join(format!("life{}-ours.jsonl", life.index));
    tracing::info!("life {}: booting rsf-server at {:?}", life.index, life.spawn);
    let pins = life_pins(cx, life);
    let pins_path = out.join(format!("life{}-pins.json", life.index));
    write(&pins_path, &serde_json::to_string_pretty(&pins).map_err(|e| e.to_string())?)?;
    let mut opts = opts.clone();
    if cx.pin_spots {
        opts.extra.extend(["+rsf.pins".into(), pins_path.display().to_string()]);
    }
    sink.take();
    let started = std::time::Instant::now();
    let outcome = if cx.fast {
        let cfg = server::config(&opts, Some((life.spawn, life.yaw)), &capture)?;
        fast::run(cfg, plan, life, until, names, cx.injects, sink)?
    } else {
        let srv = server::boot(&opts, life.spawn, life.yaw, &capture)?;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let outcome = rt.block_on(drive::run(srv.local_addr(), plan, life, until, names, cx.injects));
        srv.shutdown().map_err(|e| format!("shutdown: {e}"))?;
        outcome?
    };
    tracing::info!("life {}: replayed in {:.1}s", life.index, started.elapsed().as_secs_f64());
    let logs = sink.take();
    let log_text: String = logs
        .iter()
        .map(|l| format!("{:.6} {} {}: {}\n", l.t, l.level, l.target, l.message))
        .collect();
    write(&out.join(format!("life{}-server.log", life.index)), &log_text)?;
    let ours = session::select(
        &session::load(&capture.display().to_string())?,
        Select::Last,
        names,
    )?;
    let sides = align::Sides { plan, ours: &ours, names, logs: &logs, allow, ours_start: None, console: cx.replies };
    Ok((align::life_report(&sides, life, &outcome, until)?, outcome.remap))
}
