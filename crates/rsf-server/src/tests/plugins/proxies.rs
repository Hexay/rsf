//! Proxies and mirrors: write-back of a plugin's proxy edits, a plugin's `Kill`, `CanBuild`, the
//! player grid (`BaseEntity.Query.Server`), the map's prefabs (`World.Serialization`), the
//! SpawnHandler mirror and IOnUserApprove refusing a join.

use std::time::Duration;

use super::super::craft_fixture::lines;
use super::super::damage_fixture::player;
use super::super::harness::Harness;
use super::{barrel, entity, run};
use crate::entity::player::Player;
use crate::math::Vec3;

pub(super) const PROXIES: &str = r#"
using System.Linq;
using UnityEngine;

namespace Oxide.Plugins
{
    [Info("RsfProxies", "rsf", "1.0.0")]
    class RsfProxies : RustPlugin
    {
        string approved = "";

        object CanUserLogin(string name, string id, string ip) => id == "13" ? "rsf refused" : null;
        void OnUserApproved(string name, string id, string ip) => approved += id + ";";

        [ConsoleCommand("rsf.approved")]
        void Approved(ConsoleSystem.Arg arg) => arg.ReplyWith(approved);

        [ConsoleCommand("rsf.kill")]
        void KillOne(ConsoleSystem.Arg arg)
        {
            var e = BaseNetworkable.serverEntities.Find(new NetworkableId(ulong.Parse(arg.GetString(0))));
            e.Kill();
            arg.ReplyWith(e.IsDestroyed.ToString());
        }

        [ConsoleCommand("rsf.convar")]
        void Convar(ConsoleSystem.Arg arg)
        {
            var c = ConsoleSystem.Index.Server.Find(arg.GetString(0));
            c?.Set(arg.GetString(1));
            arg.ReplyWith(c == null ? "none" : c.String);
        }

        [ConsoleCommand("rsf.mirrors")]
        void Mirrors(ConsoleSystem.Arg arg)
        {
            var p = BasePlayer.activePlayerList[0];
            var near = new BasePlayer[4];
            int n = BaseEntity.Query.Server.GetPlayersInSphereFast(p.transform.position, 3f, near);
            var pops = SpawnHandler.Instance?.AllSpawnPopulations?.Length ?? 0;
            arg.ReplyWith($"{p.CanBuild()} {n} {World.Serialization?.world?.prefabs?.Count ?? -1} {pops}");
        }

        [ConsoleCommand("rsf.weather")]
        void Weather(ConsoleSystem.Arg arg)
        {
            var c = SingletonComponent<Climate>.Instance;
            var s = c.WeatherState;
            arg.ReplyWith($"{s.Rain:R} {s.Atmosphere.Fogginess:R} {s.Clouds.Coverage:R} {c.WeatherStateBlend:R} {c.WeatherSeedTarget} {c.WeatherStateTarget?.name}");
        }

        [ConsoleCommand("rsf.skins")]
        void Skins(ConsoleSystem.Arg arg) =>
            arg.ReplyWith(Skinnable.All == null ? "null" : $"{Skinnable.All.Length} {Rust.Workshop.Approved.All.Count}");
    }
}
"#;

/// Plugin writes to proxies reach the server; TOD sunrise and Time.time come from it.
pub(super) fn write_back(h: &mut Harness) {
    let id = barrel(h, 28.0);
    assert_eq!(run(h, &format!("rsf.write {id}")).as_deref(), Some("ok"));
    let e = entity(h, id).unwrap();
    let w = h.sim.world();
    assert_eq!(w.get::<crate::entity::Transform>(e).unwrap().position, Vec3::new(30.0, 12.0, 4.0));
    assert_eq!(crate::combat::state::health(w, e), 7.0);

    let user = h.sim.world().get::<Player>(player(h, 1)).unwrap().userid;
    assert_eq!(run(h, &format!("rsf.give {user}")).as_deref(), Some("ok"));
    let out = lines(&h.advance(Duration::from_millis(50)));
    assert!(out.iter().any(|l| l.starts_with(r#"note.inv "-151838493" "100""#)), "{out:?}");

    let reply = run(h, "rsf.sun").unwrap();
    let Some((sunrise, time)) = reply.split_once(' ') else { panic!("rsf.sun: {reply}") };
    let w = h.sim.world();
    // The harness has no sky clock: the proxy keeps 7 (with one, the server's `sun_times`).
    let want = match (w.get_resource::<crate::metabolism::tod::TodClock>(), w.get_resource::<crate::metabolism::sun::Sky>()) {
        (Some(c), Some(sky)) => crate::metabolism::sun::sun_times(sky, c.cycle.date(), c.cycle.hour).0,
        _ => 7.0,
    };
    assert!((sunrise.parse::<f32>().unwrap() - want).abs() < 0.01, "{reply} vs {want}");
    assert!(time.parse::<f32>().unwrap() > 0.0, "{reply}");
}

/// A plugin's Kill: destroyed for it at once, killed on the server after the call.
pub(super) fn kill(h: &mut Harness) {
    let id = barrel(h, 36.0);
    assert_eq!(run(h, &format!("rsf.kill {id}")).as_deref(), Some("True"));
    assert!(entity(h, id).is_none(), "the server killed it");
}

pub(super) fn mirrors(h: &mut Harness, me: bevy_ecs::entity::Entity) {
    let w = h.sim.world_mut();
    let can_build = if crate::privilege::lookup::can_build(w, me) { "True" } else { "False" };
    let prefabs = w.get_resource::<crate::world::WorldInfo>().map_or(0, |i| i.prefabs.len());
    let json = crate::populate::plugin::populations_json(w);
    let pops = serde_json::from_str::<Vec<serde_json::Value>>(&json).map_or(0, |v| v.len());
    // One connected player at its own position; populations: an empty list without a spawner.
    let want = format!("{can_build} 1 {prefabs} {pops}");
    assert_eq!(run(h, "rsf.mirrors"), Some(want));
}

/// `ConsoleSystem.Index.Server.Find(convar).Set` (EntityReducer) sets the server's variable; the
/// console line itself stays the server's.
pub(super) fn convar(h: &mut Harness) {
    assert_eq!(run(h, "rsf.convar decay.scale 0.5").as_deref(), Some("0.5"));
    let vars = h.sim.world().resource::<crate::conn::convars::ConsoleVars>();
    assert_eq!(vars.get("decay.scale"), Some("0.5"));
    assert_eq!(run(h, "decay.scale 1").as_deref(), Some(r#"decay.scale: "1""#));
    assert_eq!(run(h, "rsf.convar no.such 1").as_deref(), Some("none"));
}

/// `Climate.Instance`'s WeatherState, blend, target seed and preset are the server's Climate.Update
/// (a TOD clock and truth's presets put in for the check).
pub(super) fn weather(h: &mut Harness) {
    use crate::metabolism::{tod, weather};
    let w = h.sim.world_mut();
    let had = w.remove_resource::<tod::TodClock>();
    // 2025-06-21, 15:00.
    w.insert_resource(tod::TodClock::load(638_861_148_000_000_000, tod::TimeCurves::new(&std::array::from_fn(|h| h as f32)), 45.0));
    if !w.contains_resource::<weather::WeatherPresets>() {
        weather::load(w, &super::repo().join("out/truth/26139947/weather.json"));
    }
    h.advance(Duration::from_millis(50));
    let reply = run(h, "rsf.weather").unwrap_or_default();
    let w = h.sim.world_mut();
    let want = weather::state(w).expect("presets and a clock");
    let target = want.picks[1].map(|i| w.resource::<weather::WeatherPresets>().0.list[i].name.clone()).unwrap_or_default();
    let f: Vec<&str> = reply.split(' ').collect();
    let near = |i: usize, v: f32| (f[i].parse::<f32>().unwrap() - v).abs() < 1e-3;
    assert!(f.len() == 6 && near(0, want.state.rain) && near(1, want.state.fogginess) && near(2, want.state.coverage) && near(3, want.blend), "{reply} vs {want:?}");
    assert_eq!((f[4], f[5]), (want.seeds[1].to_string().as_str(), target.as_str()), "{reply}");
    w.remove_resource::<tod::TodClock>();
    if let Some(c) = had {
        w.insert_resource(c);
    }
}

/// `Skinnable.All` from truth skinnables.json, so `Rust.Workshop.Approved` initialises.
pub(super) fn skins(h: &mut Harness) {
    let path = super::repo().join("out/truth/26139947/skinnables.json");
    let reply = run(h, "rsf.skins").unwrap_or_default();
    let Ok(text) = std::fs::read_to_string(&path) else { return assert_eq!(reply, "null") };
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    let want = format!("{} {}", v["skinnables"].as_array().unwrap().len(), v["approvedCount"]);
    assert_eq!(reply, want);
}

/// CanUserLogin's string refuses user 13 at ConnectionAuth; user 7 was approved at its join.
pub(super) fn user_approve(h: &mut Harness) {
    h.join(9, 13);
    let w = h.sim.world_mut();
    let joined = w.query::<&Player>().iter(w).any(|p| p.userid == 13);
    assert!(!joined, "refused at approval");
    let approved = run(h, "rsf.approved").unwrap_or_default();
    assert!(approved.split(';').any(|id| id == "7") && !approved.contains("13"), "{approved}");
}
